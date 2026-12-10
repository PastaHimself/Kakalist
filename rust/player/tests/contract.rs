use kakalist_player::playlist::Playlist;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
const SAMPLE: &str = include_str!("fixtures/collection.m3u");
struct Dir(PathBuf);
impl Dir {
    fn new() -> Self {
        static ID: AtomicU64 = AtomicU64::new(0);
        let mut n = ID.fetch_add(1, Ordering::Relaxed);
        loop {
            let p =
                std::env::temp_dir().join(format!("kakalist-contract-{}-{n}", std::process::id()));
            match fs::create_dir(&p) {
                Ok(()) => return Self(p),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    n = ID.fetch_add(1, Ordering::Relaxed)
                }
                Err(e) => panic!("{e}"),
            }
        }
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_kakalist"))
}
#[test]
fn kotlin_metadata_round_trips_in_order_without_deduplicating() {
    let parsed = Playlist::read(SAMPLE.as_bytes()).unwrap();
    let out: Vec<_> = parsed
        .tracks()
        .iter()
        .map(|t| (t.artist(), t.title(), t.reference(), t.duration_label()))
        .collect();
    assert_eq!(
        out,
        [
            ("🎵A - B", "Track 1", "relative one.wav", Some("135")),
            (
                "",
                "Only - a title",
                "https://music.youtube.com/watch?v=dQw4w9WgXcQ",
                Some("-1")
            ),
            ("Artist", "Reprise", "relative one.wav", Some("0.125")),
            (
                "",
                "unlabelled+recording",
                "unlabelled+recording.flac",
                None
            ),
        ]
    );
    let mut encoded = Vec::new();
    parsed.write(&mut encoded).unwrap();
    assert_eq!(String::from_utf8(encoded.clone()).unwrap(), SAMPLE);
    assert_eq!(Playlist::read(&encoded[..]).unwrap(), parsed);
}
#[test]
fn reads_kotlin_supported_encodings_and_newlines() {
    let expected = Playlist::read(SAMPLE.as_bytes()).unwrap();
    for newline in ["\n", "\r", "\r\n"] {
        let corpus = SAMPLE.replace('\n', newline);
        let with_bom = format!("\u{feff}{corpus}");
        assert_eq!(Playlist::read(with_bom.as_bytes()).unwrap(), expected);
        for (little, bom) in [(true, false), (true, true), (false, false), (false, true)] {
            let mut bytes = Vec::new();
            if bom {
                bytes.extend(if little { [0xff, 0xfe] } else { [0xfe, 0xff] });
            }
            for word in corpus.encode_utf16() {
                bytes.extend(if little {
                    word.to_le_bytes()
                } else {
                    word.to_be_bytes()
                });
            }
            assert_eq!(Playlist::read(&bytes[..]).unwrap(), expected);
        }
    }
}
#[test]
fn rejects_invalid_encoding_and_embedded_nul_reference() {
    for bytes in [
        &[0xff, 0xfe, 3][..],
        &[0xfe, 0xff, 0xd8, 0x11][..],
        &[0xc3, 0x28][..],
        b"#EXTM3U\na\0b.wav",
    ] {
        assert!(Playlist::read(bytes).is_err());
    }
}
#[test]
fn length_hint_does_not_split_surrogate_or_leak_across_comments() {
    let text="#EXTM3U\n#METROLIST:ARTIST-LENGTH:1\n#EXTINF:-1,🎵A - B - Song\n1.wav\n#METROLIST:ARTIST-LENGTH:7\n# intervening comment\n#EXTINF:-1,🎵A - B - Song\n2.wav";
    let parsed = Playlist::read(text.as_bytes()).unwrap();
    for t in parsed.tracks() {
        assert_eq!((t.artist(), t.title()), ("🎵A", "B - Song"));
    }
}
#[test]
fn enforces_existing_track_limit() {
    let input = "a.mp3\n".repeat(kakalist_player::playlist::MAX_TRACKS + 1);
    assert!(Playlist::read(input.as_bytes()).is_err());
}
#[test]
fn export_from_cli_never_overwrites_input_or_changes_relative_path_context() {
    let d = Dir::new();
    let src = d.0.join("mix.m3u");
    fs::write(&src, SAMPLE).unwrap();
    let dst = d.0.join("copy.m3u8");
    assert!(cli()
        .arg("export")
        .arg(&src)
        .arg(&dst)
        .output()
        .unwrap()
        .status
        .success());
    assert_eq!(fs::read_to_string(&dst).unwrap(), SAMPLE);
    let existing = d.0.join("existing");
    fs::write(&existing, "keep").unwrap();
    assert!(!cli()
        .arg("export")
        .arg(&src)
        .arg(&existing)
        .output()
        .unwrap()
        .status
        .success());
    assert_eq!(fs::read_to_string(&existing).unwrap(), "keep");
    assert!(!cli()
        .arg("export")
        .arg(&src)
        .arg(&src)
        .output()
        .unwrap()
        .status
        .success());
    assert_eq!(fs::read_to_string(&src).unwrap(), SAMPLE);
    let other = d.0.join("other");
    fs::create_dir(&other).unwrap();
    assert!(!cli()
        .arg("export")
        .arg(&src)
        .arg(other.join("x.m3u"))
        .output()
        .unwrap()
        .status
        .success());
}
#[test]
fn offline_resolver_never_opens_remote_references_or_outside_files_by_default() {
    use kakalist_player::playback::{LocalMedia, PathScope};
    let dir = Dir::new();
    let outside = dir.0.join("outside.wav");
    fs::write(&outside, []).unwrap();
    let inside = dir.0.join("in");
    fs::create_dir(&inside).unwrap();
    let m = LocalMedia::new(&inside.join("mix.m3u"), PathScope::PlaylistDirectory).unwrap();
    for r in [
        "https://example.invalid/x.mp3",
        "file://example.invalid/music.wav",
        "//server/share",
        "../outside.wav",
        "file:///%ZZ",
        "missing.wav",
    ] {
        assert!(m.resolve(r).is_err(), "{r}");
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, inside.join("link.wav")).unwrap();
        assert!(m.resolve("link.wav").is_err());
    }
    let relaxed =
        LocalMedia::new(&inside.join("mix.m3u"), PathScope::AllowExternalLocalFiles).unwrap();
    assert_eq!(
        relaxed.resolve("../outside.wav").unwrap(),
        outside.canonicalize().unwrap()
    );
    assert!(relaxed.resolve("https://example.invalid/no.mp3").is_err());
    fs::write(inside.join("x + y.wav"), []).unwrap();
    #[cfg(unix)]
    assert_eq!(
        m.resolve(&format!(
            "file://localhost{}/x%20+%20y.wav",
            inside.display()
        ))
        .unwrap(),
        inside.join("x + y.wav").canonicalize().unwrap()
    );
}
fn wav(file: &Path, frequency: f32) {
    let frames = 1600u32;
    let sample_rate = 8000u32;
    let mut b = Vec::new();
    b.extend(b"RIFF");
    b.extend((36 + frames * 2).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(sample_rate.to_le_bytes());
    b.extend((sample_rate * 2).to_le_bytes());
    b.extend(2u16.to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend((frames * 2).to_le_bytes());
    for n in 0..frames {
        let s = ((n as f32 * frequency * std::f32::consts::TAU / sample_rate as f32).sin() * 1000.)
            as i16;
        b.extend(s.to_le_bytes());
    }
    fs::write(file, b).unwrap();
}
#[test]
#[ignore = "requires ffplay and ffprobe; run cargo test --locked -- --ignored"]
fn plays_real_audio_and_reports_corrupt_missing_and_remote_entries() {
    let d = Dir::new();
    wav(&d.0.join("a.wav"), 220.0);
    wav(&d.0.join("b.wav"), 440.0);
    fs::write(d.0.join("bad.wav"), "not an audio file").unwrap();
    let p = d.0.join("mix.m3u");
    fs::write(
        &p,
        "#EXTM3U\na.wav\nmissing.wav\nbad.wav\nhttps://example.invalid/x\nb.wav\n",
    )
    .unwrap();
    let run = |extra: &[&str]| {
        cli()
            .arg("play")
            .arg(&p)
            .args(extra)
            .env("SDL_AUDIODRIVER", "dummy")
            .output()
            .unwrap()
    };
    let result = run(&[]);
    let report = String::from_utf8_lossy(&result.stderr);
    assert!(!result.status.success());
    assert!(report.contains("Played 2; failed 3."), "{report}");
    assert!(
        report.contains("Track 2") && report.contains("Track 3") && report.contains("Track 4"),
        "{report}"
    );
    let start = run(&["--start", "5"]);
    let output = String::from_utf8_lossy(&start.stderr);
    assert!(start.status.success(), "{output}");
    assert!(output.contains("Played 1; failed 0."));
    assert!(!run(&["--start", "6"]).status.success());
}
