//! Synthetic rights/identity/byte-contract checks; never fetch media or infer taste.
#[path = "../examples/licensed_local_audio/catalog.rs"]
mod catalog;
#[path = "../examples/licensed_local_audio/hash_bytes.rs"]
mod hash_bytes;
use catalog::parse;
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf};
const OGA: &str =
    include_str!("../../../benchmarks/local-recommendation/direct-licensed/recordings.tsv");
const NOW: u64 = 1797010000;
fn digest(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}
fn row(recording: usize, variant: usize, b: &[u8]) -> String {
    format!("A|B\tTrack {recording}\thttps://example.org/r/{recording}\ttrack{recording}-{variant}.wav\thttps://example.org/media/{recording}-{variant}\t{}\t{}\tCC-BY-4.0\thttps://example.org/a|https://example.org/b\tx:release:one\tx:recording:{recording}\tx:artist:a|x:artist:b\t{recording}\tv{variant}\thttps://creativecommons.org/licenses/by/4.0/\tExample Hochschule\tTrack {recording} credited to A and B and Example Hochschule; unmodified.",b.len(),digest(b))
}
fn sheet(rows: &[String]) -> String {
    format!(
        "{}\n{}\n",
        OGA.lines().take(2).collect::<Vec<_>>().join("\n"),
        rows.join("\n")
    )
}
fn ok(s: &str) -> bool {
    parse(s.as_bytes(), &digest(s.as_bytes()), NOW).is_ok()
}
fn dir() -> PathBuf {
    for i in 0..1000 {
        let p = std::env::temp_dir().join(format!(
            "kakalist-public-contract-{}-{i}",
            std::process::id()
        ));
        if fs::create_dir(&p).is_ok() {
            return p;
        }
    }
    panic!("cannot create private scratch");
}
#[test]
fn bounds_and_review_freeze() {
    let s = sheet(&[row(1, 1, b"abc")]);
    assert!(ok(&s));
    assert!(parse(s.as_bytes(), &"a".repeat(64), NOW).is_err());
    assert!(parse(s.as_bytes(), &digest(s.as_bytes()), 0).is_err());
    assert!(parse(s.as_bytes(), &digest(s.as_bytes()), NOW + 91 * 86400).is_err());
    assert!(!ok(&s.replace("catalog-v1", "catalog-v2")));
    assert!(!ok(&s.replace("CC-BY-4.0", "All-Rights-Reserved")));
    assert!(!ok(&s.replace(
        "https://creativecommons.org/licenses/by/4.0/",
        "https://example.org/not-a-license"
    )));
    assert!(!ok(&s.replace("A|B\t", "A\t")));
    assert!(!ok(&s.replace("track1-1.wav", "../escape.wav")));
    assert!(!ok(&s.replace("track1-1.wav", "https://example.org/file")));
    assert!(!ok(&s.replace("x:artist:b", "x:artist:a")));
    assert!(!ok(&s.replace("and Example Hochschule;", "and unknown;")));
    assert!(!ok(&s.replace("track1-1.wav", "NUL.wav")));
    assert!(!ok(&sheet(&[])));
    assert!(parse(OGA.as_bytes(), &digest(OGA.as_bytes()), NOW).is_ok());
}
#[test]
fn same_recording_multiple_variants_one_item_no_alias_inflation() {
    let a = row(1, 1, b"a");
    let b = row(1, 2, b"b");
    let c = row(1, 3, b"c");
    let d = row(2, 1, b"d");
    let s = sheet(&[a.clone(), b.clone(), c, d.clone()]);
    let m = parse(s.as_bytes(), &digest(s.as_bytes()), NOW).unwrap();
    assert_eq!(
        (
            m.stats.releases,
            m.stats.recordings,
            m.stats.artists,
            m.stats.assets
        ),
        (1, 2, 2, 4)
    );
    for bad in [
        b.replace("Track 1", "Different title"),
        b.replace("v2\t", "v1\t"),
        b.replace("track1-2.wav", "TRACK1-1.WAV"),
        b.replace(&digest(b"b"), &digest(b"a")),
        b.replace("media/1-2", "media/1-1"),
        d.replace("x:recording:2", "x:recording:1"),
        d.replace("\t2\tv1", "\t1\tv1"),
        d.replace("A|B", "A|C"),
    ] {
        assert!(!ok(&sheet(&[a.clone(), bad])));
    }
}
#[test]
fn exact_asset_binding_fail_closed_for_missing_swapped_corrupt_or_indirect() {
    let a = row(1, 1, b"abc");
    let b = row(1, 2, b"def");
    let s = sheet(&[a, b]);
    let root = dir();
    let manifest = root.join("manifest.tsv");
    fs::write(&manifest, &s).unwrap();
    assert_eq!(catalog::read(&manifest).unwrap(), s.as_bytes());
    let m = parse(s.as_bytes(), &digest(s.as_bytes()), NOW).unwrap();
    let first = root.join("track1-1.wav");
    let second = root.join("track1-2.wav");
    fs::write(&first, b"abc").unwrap();
    assert!(m.check_stage(&root).is_err());
    fs::write(&second, b"abc").unwrap();
    assert!(m.check_stage(&root).is_err());
    fs::write(&second, b"def").unwrap();
    assert_eq!(
        m.check_stage(&root).unwrap(),
        [("x:recording:1", "v1"), ("x:recording:1", "v2")]
    );
    fs::write(&first, b"ab").unwrap();
    assert!(m.check_stage(&root).is_err());
    #[cfg(unix)]
    {
        fs::remove_file(&first).unwrap();
        let elsewhere = root.join("alternate");
        fs::write(&elsewhere, b"abc").unwrap();
        std::os::unix::fs::symlink(&elsewhere, &first).unwrap();
        assert!(m.check_stage(&root).is_err());
    }
    fs::remove_dir_all(&root).unwrap();
}
