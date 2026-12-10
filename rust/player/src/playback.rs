//! Queue control is independent of audio output. Desktop uses FFplay; mobile hosts can implement AudioOutput.
use crate::playlist::{Playlist, Track};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub trait AudioOutput {
    fn play(&mut self, file: &Path) -> Result<(), String>;
}
pub struct Ffplay;
const FORMATS: &str = "wav,mp3,flac,ogg,aac,mov,matroska,webm,aiff,ape,wv";
fn media_args(cmd: &mut Command) {
    cmd.args([
        "-v",
        "error",
        "-protocol_whitelist",
        "file",
        "-format_whitelist",
        FORMATS,
    ])
    .stdin(Stdio::null());
}
// ffplay can return 0 after a decoder or audio-device failure. Capture error-level messages,
// keep at most 4 KiB for display, and drain the pipe so the process can exit.
fn wait_for_audio(cmd: &mut Command) -> Result<(), String> {
    let mut child = cmd
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("could not start ffplay: {e}"))?;
    let mut pipe = child.stderr.take().unwrap();
    let mut error = Vec::new();
    let diagnostics = pipe
        .by_ref()
        .take(4096)
        .read_to_end(&mut error)
        .and_then(|_| io::copy(&mut pipe, &mut io::sink()));
    let status = child
        .wait()
        .map_err(|e| format!("cannot wait for ffplay: {e}"))?;
    diagnostics.map_err(|e| format!("cannot read ffplay diagnostics: {e}"))?;
    let message = String::from_utf8_lossy(&error);
    if !status.success() || !message.trim().is_empty() {
        return Err(format!("ffplay {status}: {}", message.trim()));
    }
    Ok(())
}
impl AudioOutput for Ffplay {
    fn play(&mut self, path: &Path) -> Result<(), String> {
        // Do not probe a playlist, stream, or video-only file and call that successful playback.
        let mut probe = Command::new("ffprobe");
        media_args(&mut probe);
        let result = probe
            .args([
                "-select_streams",
                "a:0",
                "-show_entries",
                "stream=codec_type",
                "-of",
                "csv=p=0",
                "-i",
            ])
            .arg(path)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
            .map_err(|e| format!("could not start ffprobe: {e}"))?;
        if !result.status.success()
            || !String::from_utf8_lossy(&result.stdout)
                .lines()
                .any(|l| l.trim() == "audio")
        {
            return Err("unreadable file or no supported audio stream".into());
        }
        let mut play = Command::new("ffplay");
        media_args(&mut play);
        play.args(["-autoexit", "-nodisp", "-nostats", "-vn", "-sn", "-i"])
            .arg(path);
        wait_for_audio(&mut play)
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PathScope {
    PlaylistDirectory,
    AllowExternalLocalFiles,
}
pub struct LocalMedia {
    root: PathBuf,
    scope: PathScope,
}
impl LocalMedia {
    pub fn new(playlist_path: &Path, scope: PathScope) -> io::Result<Self> {
        // Resolve relative entries against the location the user opened, not a process-wide CWD.
        let dir = playlist_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        Ok(Self {
            root: dir.canonicalize()?,
            scope,
        })
    }
    pub fn resolve(&self, reference: &str) -> Result<PathBuf, String> {
        let decoded;
        let mut local = reference;
        if let Some((scheme, rest)) = reference.split_once(':') {
            if scheme.eq_ignore_ascii_case("file") {
                let uri = rest
                    .strip_prefix("//")
                    .ok_or("unsupported file URI (expected file:///path)")?;
                let (authority, path) =
                    uri.split_once('/').ok_or("file URI has no absolute path")?;
                if !authority.is_empty() && !authority.eq_ignore_ascii_case("localhost") {
                    return Err("non-local file URI".into());
                }
                if path.contains(['?', '#']) {
                    return Err("file URI query/fragment is not a local audio file".into());
                }
                decoded = decode_path(&format!("/{path}"))?;
                #[cfg(windows)]
                {
                    local = if decoded.as_bytes().get(2) == Some(&b':') {
                        &decoded[1..]
                    } else {
                        &decoded
                    };
                }
                #[cfg(not(windows))]
                {
                    local = &decoded;
                }
            } else if scheme.starts_with(|c: char| c.is_ascii_alphabetic())
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
                && !(cfg!(windows) && scheme.len() == 1 && rest.starts_with(['/', '\\']))
            {
                return Err("remote or unsupported reference (offline playback only)".into());
            }
        }
        if local.starts_with("//") || local.starts_with(r"\\") || local.contains('\0') {
            return Err("unsupported non-local path".into());
        }
        let candidate = self.root.join(local);
        let resolved = candidate
            .canonicalize()
            .map_err(|e| format!("cannot open track: {e}"))?;
        if self.scope == PathScope::PlaylistDirectory && !resolved.starts_with(&self.root) {
            return Err(
                "outside playlist directory; use --allow-outside only for a trusted playlist"
                    .into(),
            );
        }
        if !resolved.is_file() {
            return Err("track is not a regular file".into());
        }
        Ok(resolved)
    }
}
fn decode_path(text: &str) -> Result<String, String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut input = text.as_bytes().iter().copied();
    while let Some(b) = input.next() {
        if b == b'%' {
            let high = input
                .next()
                .and_then(|b| char::from(b).to_digit(16))
                .ok_or("invalid file URI escape")?;
            let low = input
                .next()
                .and_then(|b| char::from(b).to_digit(16))
                .ok_or("invalid file URI escape")?;
            bytes.push((high * 16 + low) as u8);
        } else {
            bytes.push(b);
        }
    }
    String::from_utf8(bytes).map_err(|_| "file URI is not UTF-8".into())
}
pub enum QueueEvent<'a> {
    Playing {
        position: usize,
        track: &'a Track,
    },
    Failed {
        position: usize,
        track: &'a Track,
        reason: String,
    },
}
#[derive(Debug, Default, PartialEq, Eq)]
pub struct QueueReport {
    pub played: usize,
    pub failed: usize,
}
/// Positions in the public API are 1-based. Failed entries are reported and remaining tracks still run.
pub fn play_queue(
    playlist: &Playlist,
    media: &LocalMedia,
    start: usize,
    out: &mut impl AudioOutput,
    mut notify: impl FnMut(QueueEvent<'_>),
) -> Result<QueueReport, String> {
    if playlist.tracks().is_empty() {
        return Err("playlist is empty".into());
    }
    if start == 0 || start > playlist.tracks().len() {
        return Err("start position outside playlist".into());
    }
    let mut report = QueueReport::default();
    for (i, t) in playlist.tracks().iter().enumerate().skip(start - 1) {
        let res = media.resolve(t.reference()).and_then(|path| {
            notify(QueueEvent::Playing {
                position: i + 1,
                track: t,
            });
            out.play(&path)
        });
        match res {
            Ok(()) => report.played += 1,
            Err(reason) => {
                report.failed += 1;
                notify(QueueEvent::Failed {
                    position: i + 1,
                    track: t,
                    reason,
                });
            }
        }
    }
    Ok(report)
}

pub(crate) fn audio_signature(p: &Path) -> bool {
    let mut b = [0u8; 12];
    let Some(ext) = p.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    if std::fs::File::open(p)
        .and_then(|mut f| f.read_exact(&mut b))
        .is_err()
    {
        return false;
    }
    match ext.to_ascii_lowercase().as_str() {
        "wav" => &b[..4] == b"RIFF" && &b[8..] == b"WAVE",
        "flac" => &b[..4] == b"fLaC",
        "ogg" | "opus" => &b[..4] == b"OggS",
        _ => false,
    }
}
