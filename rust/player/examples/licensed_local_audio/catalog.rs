//! Nonpersonal, offline verifier for an explicitly reviewed, pinned manifest.
//! Metadata is evidence supplied by the curator, not independent rights verification.
use super::hash_bytes::verify;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::Path,
};

pub(super) const MAX_MANIFEST: usize = 256 * 1024;
const HEADER: &str = "creator_credited\ttitle\trecording_source_page\tlocal_filename\texact_publisher_media_url\tbytes\tsha256\tlicense\tcreator_profile\trelease_id\trecording_id\tartist_ids\tordinal\tvariant_id\tlicense_url\tadditional_attribution_parties\tattribution_notice";
const REVIEW_WINDOW: u64 = 90 * 86400;
type Res<T> = Result<T, &'static str>;
pub(super) fn read(path: &Path) -> Res<Vec<u8>> {
    if !fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && m.len() <= MAX_MANIFEST as u64) {
        return Err("manifest must be a bounded regular file");
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(|_| "cannot open manifest")?
        .take(MAX_MANIFEST as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "cannot read manifest")?;
    if bytes.len() > MAX_MANIFEST {
        return Err("manifest too large");
    }
    Ok(bytes)
}
#[derive(Debug, Eq, PartialEq)]
pub(super) struct Stats {
    pub(super) releases: usize,
    pub(super) recordings: usize,
    pub(super) artists: usize,
    pub(super) assets: usize,
}
struct Asset<'a> {
    recording: &'a str,
    variant: &'a str,
    file: &'a str,
    sha: &'a str,
    bytes: u64,
}
pub(super) struct Manifest<'a> {
    assets: Vec<Asset<'a>>,
    pub(super) stats: Stats,
}
fn slug(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"._-".contains(&c))
}
fn id(s: &str, kind: &str) -> bool {
    let mut p = s.split(':');
    p.next().is_some_and(slug)
        && p.next() == Some(kind)
        && p.next().is_some_and(slug)
        && p.next().is_none()
}
fn https(s: &str) -> bool {
    s.strip_prefix("https://")
        .and_then(|v| v.split_once('/'))
        .is_some_and(|(host, path)| {
            !host.is_empty()
                && !path.is_empty()
                && host.contains('.')
                && host
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b".-".contains(&c))
                && !s.contains(['\\', '|'])
                && !s.chars().any(char::is_whitespace)
        })
}
fn sha(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}
pub(super) fn parse<'a>(bytes: &'a [u8], expected: &str, now: u64) -> Res<Manifest<'a>> {
    if bytes.len() > MAX_MANIFEST
        || !sha(expected)
        || format!("{:x}", Sha256::digest(bytes)) != expected
    {
        return Err("unapproved manifest bytes");
    }
    let mut lines = std::str::from_utf8(bytes)
        .map_err(|_| "invalid manifest encoding")?
        .lines();
    let reviewed = lines
        .next()
        .and_then(|s| s.strip_prefix("#kakalist-licensed-catalog-v1\t"))
        .and_then(|s| s.parse::<u64>().ok())
        .ok_or("unknown schema or absent review time")?;
    if now
        .checked_sub(reviewed)
        .is_none_or(|age| age > REVIEW_WINDOW)
    {
        return Err("stale or future curator review");
    }
    if lines.next() != Some(HEADER) {
        return Err("invalid column header");
    }
    let (mut releases, mut artists, mut recordings, mut slots) = (
        BTreeSet::new(),
        BTreeMap::new(),
        BTreeMap::new(),
        BTreeMap::new(),
    );
    let (mut files, mut urls, mut hashes, mut variants) = (
        BTreeSet::new(),
        BTreeSet::new(),
        BTreeSet::new(),
        BTreeSet::new(),
    );
    let mut total = 0u64;
    let mut assets = Vec::new();
    for line in lines {
        if assets.len() >= 256 {
            return Err("asset limit");
        }
        let p: [&str; 17] = line
            .split('\t')
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| "invalid row width")?;
        if p.iter()
            .any(|s| s.is_empty() || s.trim() != *s || s.chars().any(char::is_control))
        {
            return Err("missing or invalid metadata");
        }
        let [credits, title, source, file, url, len, sum, license, profiles, release, recording, ids, ord, variant, license_url, parties, notice] =
            p;
        if !matches!(
            (license, license_url),
            (
                "CC0-1.0",
                "https://creativecommons.org/publicdomain/zero/1.0/"
            ) | ("CC-BY-4.0", "https://creativecommons.org/licenses/by/4.0/")
                | ("CC-BY-3.0", "https://creativecommons.org/licenses/by/3.0/")
        ) {
            return Err("unsupported rights declaration");
        }
        if !id(release, "release")
            || !id(recording, "recording")
            || !slug(variant)
            || !https(source)
            || !https(url)
        {
            return Err("invalid identity or source");
        }
        if notice == "-"
            || (!parties.eq("-")
                && parties
                    .split('|')
                    .any(|v| v.trim().is_empty() || !notice.contains(v)))
        {
            return Err("missing attribution notice or additional credited party");
        }
        let credits: Vec<_> = credits.split('|').collect();
        let profiles: Vec<_> = profiles.split('|').collect();
        let artist_ids: Vec<_> = ids.split('|').collect();
        if credits.is_empty()
            || credits.len() > 8
            || credits.len() != profiles.len()
            || profiles.len() != artist_ids.len()
        {
            return Err("incomplete credits");
        }
        let mut seen = BTreeSet::new();
        for ((a, c), u) in artist_ids.into_iter().zip(credits).zip(profiles) {
            if !id(a, "artist")
                || !seen.insert(a)
                || c.trim().is_empty()
                || !notice.contains(c)
                || !https(u)
                || artists.insert(a, (c, u)).is_some_and(|v| v != (c, u))
            {
                return Err("ambiguous artist or credit");
            }
        }
        let ordinal = ord.parse::<u16>().map_err(|_| "invalid ordinal")?;
        if ordinal == 0
            || slots
                .insert((release, ordinal), recording)
                .is_some_and(|old| old != recording)
        {
            return Err("ambiguous release slot");
        }
        releases.insert(release);
        let identity = (
            release, ordinal, ids, title, source, license, parties, notice,
        );
        if recordings
            .insert(recording, identity)
            .is_some_and(|old| old != identity)
        {
            return Err("recording metadata conflict");
        }
        let stem = file
            .split('.')
            .next()
            .unwrap_or_default()
            .to_ascii_uppercase();
        if file.ends_with('.')
            || matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || (stem.len() == 4
                && (stem.starts_with("COM") || stem.starts_with("LPT"))
                && stem.as_bytes()[3].is_ascii_digit())
            || file.starts_with('.')
            || file.len() > 128
            || !file
                .bytes()
                .all(|v| v.is_ascii_alphanumeric() || b"._-".contains(&v))
            || !files.insert(file.to_ascii_lowercase())
            || !urls.insert(url)
            || !sha(sum)
            || !hashes.insert(sum)
            || !variants.insert((recording, variant))
        {
            return Err("unsafe or duplicate asset");
        }
        let n = len.parse::<u64>().map_err(|_| "invalid length")?;
        if n == 0 || n > 64 * 1024 * 1024 {
            return Err("invalid asset size");
        }
        total += n;
        if total > 256 * 1024 * 1024 {
            return Err("staging budget");
        }
        assets.push(Asset {
            recording,
            variant,
            file,
            sha: sum,
            bytes: n,
        });
    }
    if assets.is_empty() {
        return Err("empty catalog");
    }
    let stats = Stats {
        releases: releases.len(),
        recordings: recordings.len(),
        artists: artists.len(),
        assets: assets.len(),
    };
    Ok(Manifest { assets, stats })
}
impl Manifest<'_> {
    // Return identities only after ALL specified variants match the reviewed bytes.
    pub(super) fn check_stage(&self, root: &Path) -> Res<Vec<(&str, &str)>> {
        let mut verified = Vec::new();
        for a in &self.assets {
            let path = root.join(a.file);
            if !fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() && m.len() == a.bytes)
                || !verify(&path, a.sha)
            {
                return Err("missing, indirect, wrong-size or incorrect staged asset bytes");
            }
            verified.push((a.recording, a.variant));
        }
        Ok(verified)
    }
}
