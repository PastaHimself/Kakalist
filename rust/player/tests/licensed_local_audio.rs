//! Deterministic offline regressions; the real-media check is a manually invoked example.
#[path = "../examples/licensed_local_audio/hash_bytes.rs"]
mod hash_bytes;
#[path = "../examples/licensed_local_audio/support.rs"]
mod proof;
use kakalist_player::playback::{LocalMedia, PathScope};
use proof::{candidates, curated, select_with, Record};
use std::{fs, io, path::PathBuf};
fn select(media: &LocalMedia, allowed: &[&Record<'_>], selected: &str) -> bool {
    select_with(media, allowed, selected, false)
}
struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn fixture_dir() -> Dir {
    for i in 0..1000 {
        let p = std::env::temp_dir().join(format!(
            "kakalist-licensed-fixture-{}-{i}",
            std::process::id()
        ));
        match fs::create_dir(&p) {
            Ok(()) => return Dir(p),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => panic!("{e}"),
        }
    }
    panic!("no isolated fixture directory")
}
fn wav(sample: i16) -> Vec<u8> {
    let mut b = b"RIFF".to_vec();
    b.extend(236u32.to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(8000u32.to_le_bytes());
    b.extend(16000u32.to_le_bytes());
    b.extend(2u16.to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend(200u32.to_le_bytes());
    for _ in 0..100 {
        b.extend(sample.to_le_bytes())
    }
    b
}
#[test]
fn two_authored_audio_fixtures_select_verified_bytes_then_reject_swap_or_omission() {
    let root = fixture_dir();
    let media = LocalMedia::new(&root.0.join("catalog.m3u"), PathScope::PlaylistDirectory).unwrap();
    let mut rows = [
        Record {
            recording: "fixture:release-a:01",
            artist: "fixture:artist-a",
            file: "a.wav",
            sha: "e5f04ac6dac6130cf55263e07c27c73c7ac8f638d0f342b050db249c7eb4ac63",
        },
        Record {
            recording: "fixture:release-b:01",
            artist: "fixture:artist-b",
            file: "b.wav",
            sha: "3a0a71de6b83c99c3214c008c6074fe7d561556a469fce053e8bdf5db57666f5",
        },
    ];
    fs::write(root.0.join("a.wav"), wav(120)).unwrap();
    assert_eq!(
        candidates(&media, &rows)
            .unwrap()
            .iter()
            .map(|r| r.recording)
            .collect::<Vec<_>>(),
        [rows[0].recording]
    );
    fs::write(root.0.join("b.wav"), wav(-350)).unwrap();
    let allowed = candidates(&media, &rows).unwrap();
    assert_eq!(
        allowed.iter().map(|r| r.recording).collect::<Vec<_>>(),
        [rows[0].recording, rows[1].recording]
    );
    assert!(select(&media, &allowed, "fixture:release-b:01"));
    assert!(!select(&media, &allowed[..1], "fixture:release-b:01"));
    fs::write(root.0.join("b.wav"), wav(120)).unwrap();
    assert!(!select(&media, &allowed, "fixture:release-b:01"));
    assert_eq!(
        candidates(&media, &rows)
            .unwrap()
            .iter()
            .map(|r| r.recording)
            .collect::<Vec<_>>(),
        [rows[0].recording]
    );
    rows[1].file = "../a.wav";
    assert!(candidates(&media, &rows).is_err());
    rows[1].file = "https://invalid.example/a.wav";
    assert!(candidates(&media, &rows).is_err());
    rows[1].file = "b.wav";
    rows[1].recording = rows[0].recording;
    assert!(candidates(&media, &rows).is_err());
}

#[test]
fn public_manifest_without_local_material_is_not_playable() {
    let root = fixture_dir();
    let media = LocalMedia::new(&root.0.join("catalog.m3u"), PathScope::PlaylistDirectory).unwrap();
    assert!(candidates(&media, &curated()).unwrap().is_empty());
}
