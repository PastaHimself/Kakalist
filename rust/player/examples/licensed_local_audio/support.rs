//! Offline engineering proof, not an app path. No network, downloads, playback device or UI.
use kakalist_player::{
    playback::{play_queue, AudioOutput, LocalMedia},
    playlist::Playlist,
    recommend::discovery_pool::{
        compose_soft, Availability, Entry, Hearing, Inputs, Lane, Origin, Policy,
    },
};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::{self, Read},
    path::Path,
};

pub(super) struct Record<'a> {
    /// Curator-verified namespaced IDs, never a guess based on a title/artist label.
    pub(super) recording: &'a str,
    pub(super) artist: &'a str,
    pub(super) file: &'a str,
    pub(super) sha: &'a str,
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
pub(super) fn candidates<'a>(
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
pub(super) fn select_with(
    media: &LocalMedia,
    allowed: &[&Record<'_>],
    selected: &str,
    decode: bool,
) -> bool {
    let Some(row) = allowed.iter().find(|r| r.recording == selected) else {
        return false;
    };
    // Only the validated, user-selected record, never the rest of the ranked shelf.
    let Ok(playlist) = Playlist::read(format!("#EXTM3U\n{}\n", row.file).as_bytes()) else {
        return false;
    };
    matches!(play_queue(&playlist,media,1,&mut CheckBytes(row.sha,decode),|_|{}),Ok(r) if r.played==1 && r.failed==0)
}
// The only external rows this test accepts are the manually reviewed, repository-pinned records.
const CATALOG: &str =
    include_str!("../../../../benchmarks/local-recommendation/direct-licensed/recordings.tsv");
pub(super) fn curated() -> Vec<Record<'static>> {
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
