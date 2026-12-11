//! Offline engineering proof, not an app path. No network, downloads, playback device or UI.
use kakalist_player::{
    playback::{play_queue, AudioOutput, LocalMedia, PathScope},
    playlist::Playlist,
    recommend::discovery_pool::{
        compose_soft, Availability, Entry, Hearing, Inputs, Lane, Origin, Policy,
    },
};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};

struct Record<'a> {
    /// Curator-verified namespaced IDs, never a guess based on a title/artist label.
    recording: &'a str,
    artist: &'a str,
    file: &'a str,
    sha: &'a str,
}
fn verify(path: &Path, expected: &str) -> bool {
    const MAX: u64 = 64 * 1024 * 1024;
    let Ok(f) = File::open(path) else {
        return false;
    };
    if !matches!(f.metadata(),Ok(m) if m.is_file() && m.len()>0 && m.len()<=MAX) {
        return false;
    }
    let mut hash = Sha256::new();
    matches!(io::copy(&mut f.take(MAX+1),&mut hash),Ok(n) if n>0 && n<=MAX)
        && format!("{:x}", hash.finalize()) == expected
}
// The fixture is tiny and static; do not hash a production library at Home startup.
fn candidates<'a>(
    media: &LocalMedia,
    rows: &'a [Record<'a>],
) -> Result<Vec<&'a Record<'a>>, &'static str> {
    if rows.len() > 16 {
        return Err("fixture limit");
    }
    let mut ids = BTreeSet::new();
    let mut hashes = BTreeSet::new();
    let mut artists = BTreeMap::new();
    let mut catalog = Vec::new();
    let mut order = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        if r.recording.is_empty()
            || r.artist.is_empty()
            || !ids.insert(r.recording)
            || !hashes.insert(r.sha)
            || r.sha.len() != 64
            || !r
                .sha
                .bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
            || r.file.is_empty()
            || r.file.starts_with('.')
            || !r
                .file
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        {
            return Err("invalid or ambiguous fixture identity");
        }
        let next = artists.len() as u32 + 1;
        let artist = *artists.entry(r.artist).or_insert(next);
        let id = i as u32 + 1;
        order.push(id);
        let ok = media.resolve(r.file).is_ok_and(|p| verify(&p, r.sha));
        catalog.push(Entry {
            media: id,
            trusted_recording: None,
            artist,
            hearing: Hearing::UnheardInLocalHistory,
            policy: Policy::Allowed,
            availability: if ok {
                Availability::Confirmed
            } else {
                Availability::Unavailable
            },
        });
    }
    let empty = Lane {
        origin: Origin::Unknown,
        ranked: &[],
    };
    compose_soft(Inputs {
        local_consent: true,
        catalog_origin: Origin::LicensedOffline,
        catalog: &catalog,
        recent_seed: None,
        taste_seed: None,
        recent: empty,
        taste: empty,
        library: Lane {
            origin: Origin::LicensedOffline,
            ranked: &order,
        },
        limit: 10,
    })
    .map(|picks| picks.iter().map(|p| &rows[p.media as usize - 1]).collect())
    .map_err(|_| "invalid snapshot")
}
struct CheckBytes<'a>(&'a str, bool);
impl AudioOutput for CheckBytes<'_> {
    fn play(&mut self, path: &Path) -> Result<(), String> {
        if !verify(path, self.0) {
            return Err("selected bytes changed".into());
        }
        if self.1 {
            // Explicit optional host check: consume the selected audio stream in full, no sound device.
            let status = std::process::Command::new("ffmpeg")
                .args([
                    "-nostdin",
                    "-v",
                    "error",
                    "-xerror",
                    "-protocol_whitelist",
                    "file",
                    "-format_whitelist",
                    "wav,ogg,mp3",
                    "-i",
                ])
                .arg(path)
                .args(["-map", "0:a:0", "-vn", "-sn", "-dn", "-f", "null", "-"])
                .status()
                .map_err(|_| "ffmpeg is required for staged test")?;
            if !status.success() {
                return Err("full file-only audio decode failed".into());
            }
        }
        Ok(())
    }
}
fn select_with(media: &LocalMedia, allowed: &[&Record<'_>], selected: &str, decode: bool) -> bool {
    let Some(row) = allowed.iter().find(|r| r.recording == selected) else {
        return false;
    };
    // Only the validated, user-selected record, never the rest of the ranked shelf.
    let Ok(playlist) = Playlist::read(format!("#EXTM3U\n{}\n", row.file).as_bytes()) else {
        return false;
    };
    matches!(play_queue(&playlist,media,1,&mut CheckBytes(row.sha,decode),|_|{}),Ok(r) if r.played==1 && r.failed==0)
}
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

// The only external rows this test accepts are the manually reviewed, repository-pinned records.
const CATALOG: &str =
    include_str!("../../../benchmarks/local-recommendation/direct-licensed/recordings.tsv");
fn curated() -> Vec<Record<'static>> {
    let mut tracks = BTreeSet::new();
    let mut artists = BTreeSet::new();
    let rows: Vec<_> = CATALOG
        .lines()
        .skip(1)
        .map(|line| {
            let p: Vec<_> = line.split('\t').collect();
            assert_eq!(p.len(), 9);
            assert!(
                p[2].starts_with("https://opengameart.org/content/")
                    && p[4].starts_with("https://opengameart.org/sites/default/files/")
            );
            assert!(p[8].starts_with("https://opengameart.org/users/"));
            assert!(tracks.insert(p[2]) && artists.insert(p[8]));
            assert_eq!(p[7], "CC0-1.0");
            Record {
                recording: p[2],
                artist: p[8],
                file: p[3],
                sha: p[6],
            }
        })
        .collect();
    assert_eq!(rows.len(), 3);
    rows
}
#[test]
fn public_manifest_without_local_material_is_not_playable() {
    let root = fixture_dir();
    let media = LocalMedia::new(&root.0.join("catalog.m3u"), PathScope::PlaylistDirectory).unwrap();
    assert!(candidates(&media, &curated()).unwrap().is_empty());
}
#[test]
#[ignore = "requires explicit staging of the three exact CC0 audio files; never downloads"]
fn staged_cc0_catalog_selects_three_distinct_creator_posted_recordings() {
    let root = PathBuf::from(
        std::env::var_os("KAKALIST_CC0_FIXTURE_DIR")
            .expect("supply the dedicated fixture directory"),
    );
    let media = LocalMedia::new(&root.join("catalog.m3u"), PathScope::PlaylistDirectory).unwrap();
    let rows = curated();
    let allowed = candidates(&media, &rows).unwrap();
    assert_eq!(allowed.len(), 3);
    for row in &rows {
        assert!(select_with(&media, &allowed, row.recording, true));
    }
    assert!(!select(&media, &allowed, "not-in-catalog"));
}
