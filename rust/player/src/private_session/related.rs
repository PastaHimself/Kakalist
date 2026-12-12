//! Explicit co-membership over immutable Android WAV copies. No artist guesses,
//! event histories, network, automatic queue edits, or reading PCM to rank.
use super::{audio_name, dir, snapshot_id, validate, Library};
use sha2::{Digest, Sha256};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::Path;

const SETS: usize = 64;
const PICKS: usize = 6;

// Only tiny private snapshots produced from the Android copy paths, not
// arbitrary imported tables, URLs, nested directories or old provider queues.
fn names(lib: &Library, root: &Path, id: &str) -> Option<Vec<String>> {
    if !snapshot_id(id) {
        return None;
    }
    let file = fs::symlink_metadata(root.join(format!("{id}.kkl"))).ok()?;
    if !file.is_file() || file.len() > 8192 {
        return None;
    }
    let (entry, list) = lib.load(id).ok()?;
    let stem = entry.source.file_stem()?.to_str()?;
    if entry.source.parent() != Some(root.join("media").as_path())
        || entry.source.extension()?.to_str()? != "m3u"
        || stem.len() != 32
        || !stem.bytes().all(|b| b.is_ascii_hexdigit())
        || !(1..=48).contains(&list.tracks().len())
    {
        return None;
    }
    list.tracks()
        .iter()
        .map(|t| {
            let name = t.reference();
            audio_name(name).then(|| name.to_owned())
        })
        .collect()
}

// The snapshot ID is derived from its path. Bind a pick to the *ordered*
// source and destination too, so replacing a playlist cannot retarget it.
fn proof(a: &[String], i: usize, b: &[String], j: usize) -> String {
    let mut sha = Sha256::new();
    for (tracks, n) in [(a, i), (b, j)] {
        sha.update([tracks.len() as u8, n as u8]);
        for name in tracks {
            sha.update(name.as_bytes()); // each is exactly 68 bytes
        }
    }
    format!("{:x}", sha.finalize())
}

fn ready(root: &Path, names: &[String], seen: &mut HashMap<String, bool>) -> bool {
    names.iter().all(|name| {
        *seen
            .entry(name.clone())
            .or_insert_with(|| validate(&root.join("media").join(name), root).is_some())
    })
}

pub(super) fn find(
    path: &str,
    id: &str,
    seed: usize,
    cancelled: &mut impl FnMut() -> bool,
) -> Option<String> {
    let root = dir(path)?;
    let lib = Library::open_existing(root.clone()).ok()?;
    let source = names(&lib, &root, id)?;
    let selected = source.get(seed)?;
    let mut seen = HashMap::new();
    if cancelled() || !ready(&root, &source, &mut seen) {
        return None;
    }
    let mut siblings = Vec::new();
    for (n, entry) in fs::read_dir(&root).ok()?.enumerate() {
        if n >= 1024 || (n % 32 == 0 && cancelled()) {
            return None;
        }
        let file = entry.ok()?.file_name();
        if let Some(other) = file.to_str().and_then(|s| s.strip_suffix(".kkl")) {
            if other != id && snapshot_id(other) {
                siblings.push(other.to_owned());
            }
        }
    }
    siblings.sort_unstable();
    let truncated = siblings.len() > SETS;
    let mut groups = BTreeSet::new();
    let mut hits = BTreeMap::new();
    for other in siblings.into_iter().take(SETS) {
        if cancelled() {
            return None;
        }
        let Some(tracks) = names(&lib, &root, &other) else {
            continue;
        };
        if !tracks.contains(selected) {
            continue;
        }
        let members = tracks.iter().cloned().collect::<BTreeSet<_>>();
        if members.iter().all(|m| source.contains(m))
            || groups.contains(&members)
            || !ready(&root, &tracks, &mut seen)
        {
            continue;
        }
        for (j, name) in tracks.iter().enumerate() {
            if source.contains(name) || tracks[..j].contains(name) {
                continue;
            }
            let hit = hits
                .entry(name.clone())
                .or_insert_with(|| (0usize, other.clone(), j, proof(&source, seed, &tracks, j)));
            hit.0 += 1;
        }
        groups.insert(members);
    }
    let mut rows: Vec<_> = hits.into_values().collect();
    rows.sort_unstable_by(|a, b| (Reverse(a.0), &a.1, a.2).cmp(&(Reverse(b.0), &b.1, b.2)));
    let mut result = format!("related1 {seed} {}", u8::from(truncated));
    for (count, target, occurrence, token) in rows.into_iter().take(PICKS) {
        result.push_str(&format!("\n{target} {occurrence} {count} {token}"));
    }
    (!cancelled()).then_some(result)
}

/// Re-check only the selected pair, not the entire pool. The existing saved
/// session path then validates files again when the user explicitly plays.
pub(super) fn check(
    path: &str,
    id: &str,
    seed: usize,
    target: &str,
    index: usize,
    token: &str,
) -> bool {
    let verify = || -> Option<bool> {
        let root = dir(path)?;
        let lib = Library::open_existing(root.clone()).ok()?;
        let source = names(&lib, &root, id)?;
        let tracks = names(&lib, &root, target)?;
        let mut seen = HashMap::new();
        Some(
            id != target
                && tracks.contains(source.get(seed)?)
                && !source.contains(tracks.get(index)?)
                && proof(&source, seed, &tracks, index) == token
                && ready(&root, &source, &mut seen)
                && ready(&root, &tracks, &mut seen),
        )
    };
    verify().unwrap_or(false)
}
