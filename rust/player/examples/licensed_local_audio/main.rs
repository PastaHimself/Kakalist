//! Explicit manual verification only; no asset discovery, downloads, or Cargo ignored tests.
mod catalog;
mod hash_bytes;
mod support;
use kakalist_player::playback::{LocalMedia, PathScope};
use std::{
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use support::{candidates, curated, select_with};

fn run() -> Result<(), &'static str> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "cannot establish review time")?
        .as_secs();
    if let [flag, path, pin, stage] = args.as_slice() {
        if flag != "--reviewed-manifest" {
            return Err("expected --reviewed-manifest MANIFEST APPROVED_SHA256 PRIVATE_STAGE");
        }
        let bytes = catalog::read(Path::new(path))?;
        let manifest = catalog::parse(&bytes, pin.to_str().ok_or("invalid manifest digest")?, now)?;
        let checked = manifest.check_stage(Path::new(stage))?;
        println!("Verified {} pinned asset(s) for {} recording(s), {} artist(s), {} release(s). Catalog bytes only; no history, recommendation, decoder or device claim.",
            checked.len(),manifest.stats.recordings,manifest.stats.artists,manifest.stats.releases);
        return Ok(());
    }
    let [stage] = args.as_slice() else {
        return Err(
            "expected PRIVATE_STAGE or --reviewed-manifest MANIFEST APPROVED_SHA256 PRIVATE_STAGE",
        );
    };
    let root = PathBuf::from(stage);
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
