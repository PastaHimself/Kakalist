//! User-selected M3U snapshots in the existing private profile. No Room database or network.
use crate::{
    library::Library,
    playback::{LocalMedia, PathScope},
};
use serde_json::{json, Value};
use std::{
    error::Error,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};
type R<T> = Result<T, Box<dyn Error>>;
const LIMIT: usize = 512;
// Do not feed a playlist/disguised remote manifest to a decoder merely on its file suffix.
// This initial vertical slice deliberately accepts standalone WAV, FLAC, and Ogg only.
fn audio_signature(p: &Path) -> bool {
    let mut b = [0u8; 12];
    let Some(ext) = p.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    if fs::File::open(p)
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
#[path = "offline_lrc.rs"]
mod offline_lrc;
pub fn bridge(input: impl Read, mut out: impl Write) -> R<()> {
    let root =
        PathBuf::from(std::env::var_os("KAKALIST_LIBRARY_DIR").ok_or("no specific profile")?);
    if !root.is_absolute() {
        return Err("invalid profile".into());
    }
    let lib = Library::open_existing(root)?;
    let mut buf = vec![];
    input.take(16_385).read_to_end(&mut buf)?;
    if buf.len() > 16_384 {
        return Err("request too large".into());
    }
    let q: Value = serde_json::from_slice(&buf)?;
    let o = q.as_object().ok_or("invalid request")?;
    if o.len() != 3 || q["v"] != 1 {
        return Err("invalid schema".into());
    }
    let value = q["value"].as_str().ok_or("invalid value")?;
    let result = match q["op"].as_str() {
        Some("lyrics") => json!({"v":1,"rows":offline_lrc::read(Path::new(value))?}),
        Some(op @ ("archive" | "restore")) => {
            if op == "archive" {
                lib.archive(value)?
            } else {
                lib.restore_archived(value)?
            }
            json!({"v":1,"id":value})
        }
        Some(op @ ("list" | "archived")) if value.is_empty() => {
            let index = if op == "list" {
                lib.list()?
            } else {
                lib.archived()?
            };
            if index.entries.len() > LIMIT {
                return Err("too many snapshots".into());
            }
            json!({"v":1,"warnings":index.warnings.len(),"rows":index.entries.into_iter().map(|e|json!([e.id,e.name(),e.tracks])).collect::<Vec<_>>()})
        }
        Some("import") => {
            let p = Path::new(value);
            let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("");
            if !p.is_absolute()
                || !(ext.eq_ignore_ascii_case("m3u") || ext.eq_ignore_ascii_case("m3u8"))
                || !fs::symlink_metadata(p)?.file_type().is_file()
            {
                return Err("choose a local M3U file".into());
            }
            // Check the UI capacity before committing a replacement; do not change a valid previous snapshot on rejection.
            let x = lib.import_with_count(p, 1..=LIMIT)?;
            json!({"v":1,"id":x.entry.id,"count":x.entry.tracks,"replaced":x.replaced})
        }
        Some("tracks" | "queue") => {
            let (e, p) = lib.load(value)?;
            if p.tracks().is_empty() || p.tracks().len() > LIMIT {
                return Err("empty or too many tracks".into());
            }
            let media = LocalMedia::new(&e.source, PathScope::PlaylistDirectory)?;
            let queue = q["op"] == "queue";
            use sha2::{Digest, Sha256};
            let mut digest = Sha256::new();
            p.write(&mut digest)?;
            let fingerprint = format!("{:x}", digest.finalize());
            let mut rows = vec![];
            for (i, t) in p.tracks().iter().enumerate() {
                let path = media.resolve(t.reference()).ok();
                let playable = path.as_deref().is_some_and(audio_signature);
                let mut row =
                    json!({"ordinal":i,"title":t.title(),"artist":t.artist(),"available":playable});
                if queue {
                    if !playable {
                        return Err(
                            "queue contains missing, prohibited, or unsupported media".into()
                        );
                    }
                    row["path"] = json!(path
                        .ok_or("missing audio")?
                        .to_str()
                        .ok_or("non-UTF8 media path")?);
                }
                rows.push(row);
            }
            json!({"v":1,"id":e.id,"name":e.name(),"fingerprint":fingerprint,"rows":rows})
        }
        _ => return Err("unknown operation".into()),
    };
    let b = serde_json::to_vec(&result)?;
    if b.len() > 3 * 1024 * 1024 {
        return Err("reply too large".into());
    }
    out.write_all(&b)?;
    Ok(())
}
