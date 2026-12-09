#![forbid(unsafe_code)]
use kakalist_player::playback::{play_queue, Ffplay, LocalMedia, PathScope, QueueEvent};
use kakalist_player::playlist::Playlist;
use std::ffi::OsString;
use std::fs::OpenOptions;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const HELP: &str = "Kakalist native offline playlist player
  kakalist inspect PLAYLIST
  kakalist export PLAYLIST NEW_FILE
  kakalist play PLAYLIST [--start N] [--allow-outside]

inspect reads M3U/M3U8 without fetching online entries. export writes a new UTF-8
M3U beside the source, preserving relative paths; existing files are never replaced.
play needs ffprobe and ffplay on PATH. It plays only local files inside the playlist
directory by default. Failed entries are reported; any failure gives a nonzero exit.";
fn parent(path: &Path) -> io::Result<PathBuf> {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .canonicalize()
}
fn export(src: &Path, to: &Path, list: &Playlist) -> io::Result<()> {
    if parent(src)? != parent(to)? {
        return Err(io::Error::other(
            "export beside the source to preserve relative track references",
        ));
    }
    let file = OpenOptions::new().write(true).create_new(true).open(to)?;
    let mut out = BufWriter::new(file);
    let result = list
        .write(&mut out)
        .and_then(|_| out.flush())
        .and_then(|_| out.get_ref().sync_all());
    drop(out);
    if result.is_err() {
        let _ = std::fs::remove_file(to);
    }
    result
}
fn run(args: Vec<OsString>) -> Result<(), String> {
    let command = args.first().and_then(|x| x.to_str()).unwrap_or("");
    if args.is_empty() || (args.len() == 1 && matches!(command, "-h" | "--help" | "help")) {
        println!("{HELP}");
        return Ok(());
    }
    if !matches!(command, "inspect" | "export" | "play") || args.len() < 2 {
        return Err(HELP.into());
    }
    let src = Path::new(&args[1]);
    let list = Playlist::open(src).map_err(|e| format!("cannot read playlist: {e}"))?;
    match command {
        "inspect" if args.len() == 2 => {
            let mut out = io::stdout().lock();
            for (i, t) in list.tracks().iter().enumerate() {
                writeln!(
                    out,
                    "{}\t{}\t{}\t{}",
                    i + 1,
                    t.artist().escape_debug(),
                    t.title().escape_debug(),
                    t.reference().escape_debug()
                )
                .map_err(|e| e.to_string())?;
            }
            Ok(())
        }
        "export" if args.len() == 3 => {
            export(src, Path::new(&args[2]), &list).map_err(|e| format!("export failed: {e}"))
        }
        "play" => {
            let mut scope = PathScope::PlaylistDirectory;
            let mut start = 1;
            let mut opts = args[2..].iter();
            while let Some(opt) = opts.next() {
                match opt.to_str() {
                    Some("--allow-outside") => scope = PathScope::AllowExternalLocalFiles,
                    Some("--start") => {
                        start = opts
                            .next()
                            .and_then(|x| x.to_str())
                            .and_then(|s| s.parse().ok())
                            .ok_or("--start needs a positive track number")?
                    }
                    _ => return Err(HELP.into()),
                }
            }
            let media = LocalMedia::new(src, scope).map_err(|e| e.to_string())?;
            let result = play_queue(&list, &media, start, &mut Ffplay, |ev| match ev {
                QueueEvent::Playing { position, track } => eprintln!(
                    "Playing {position}/{}: {}",
                    list.tracks().len(),
                    track.title().escape_debug()
                ),
                QueueEvent::Failed {
                    position,
                    track,
                    reason,
                } => eprintln!(
                    "Track {position} [{}]: {}",
                    track.reference().escape_debug(),
                    reason.escape_debug()
                ),
            })?;
            let summary = format!("Played {}; failed {}.", result.played, result.failed);
            if result.failed > 0 {
                Err(summary)
            } else {
                eprintln!("{summary}");
                Ok(())
            }
        }
        _ => Err(HELP.into()),
    }
}
fn main() -> ExitCode {
    match run(std::env::args_os().skip(1).collect()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
