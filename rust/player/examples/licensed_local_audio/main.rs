//! Explicit manual verification only; no asset discovery, downloads, or Cargo ignored tests.
mod support;
use kakalist_player::playback::{LocalMedia, PathScope};
use std::path::PathBuf;
use support::{candidates, curated, select_with};

fn run() -> Result<(), &'static str> {
    let mut args = std::env::args_os().skip(1);
    let root = PathBuf::from(
        args.next()
            .ok_or("usage: licensed_local_audio PRIVATE_STAGING_DIRECTORY")?,
    );
    if args.next().is_some() {
        return Err("expected exactly one private staging directory");
    }
    let media = LocalMedia::new(&root.join("catalog.m3u"), PathScope::PlaylistDirectory)
        .map_err(|_| "cannot open staging directory")?;
    let rows = curated();
    let allowed = candidates(&media, &rows)?;
    if allowed.len() != rows.len() {
        return Err("missing or incorrect bytes for one or more pinned recordings");
    }
    for row in &rows {
        if !select_with(&media, &allowed, row.recording, true) {
            return Err("recording could not be verified and fully decoded");
        }
    }
    println!(
        "Verified and fully decoded {} pinned recordings (local files only).",
        rows.len()
    );
    Ok(())
}
fn main() {
    if let Err(msg) = run() {
        eprintln!("{msg}");
        std::process::exit(1);
    }
}
