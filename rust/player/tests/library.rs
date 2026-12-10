use kakalist_player::library::Library;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};
struct Tmp(PathBuf);
impl Tmp {
    fn new() -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let p = std::env::temp_dir().join(format!(
            "kakalist-lib-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn library(p: &Path) -> Library {
    Library::open(p.join("private")).unwrap()
}
#[test]
fn persistent_atomic_snapshots() {
    let t = Tmp::new();
    let lib = library(&t.0);
    let src = t.0.join("mix.m3u");
    fs::write(&src, b"a.wav\na.wav\n").unwrap();
    let first = lib.import(&src).unwrap();
    assert!(!first.replaced);
    let id = first.entry.id;
    let snapshot = t.0.join("private").join(format!("{id}.kkl"));
    let bytes = fs::read(&snapshot).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(t.0.join("private"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
        assert_eq!(
            fs::metadata(&snapshot).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    fs::write(&src, [0xff, 0xfe, 0x25]).unwrap();
    assert!(lib.import(&src).is_err());
    assert_eq!(bytes, fs::read(&snapshot).unwrap());
    let names: Vec<_> = fs::read_dir(t.0.join("private"))
        .unwrap()
        .map(|x| x.unwrap().file_name())
        .collect();
    assert_eq!(names.len(), 2);
    assert!(names.iter().any(|x| x == "catalog-writer-v1.lock"));
    assert!(names.iter().any(|x| x == snapshot.file_name().unwrap()));
    fs::write(&src, b"second.wav\n").unwrap();
    let second = lib.import(&src).unwrap();
    assert!(second.replaced);
    assert_eq!(second.entry.id, id);
    fs::remove_file(&src).unwrap();
    let reopened = library(&t.0);
    let (e, l) = reopened.load(&id).unwrap();
    assert_eq!(e.tracks, 1);
    assert_eq!(l.tracks()[0].reference(), "second.wav");
    assert!(reopened.import(&src).is_err());
    assert!(reopened.load("../x").is_err());
    let mut damaged = fs::read(&snapshot).unwrap();
    damaged[11] = 2;
    fs::write(&snapshot, &damaged).unwrap();
    assert_eq!(lib.list().unwrap().warnings.len(), 1);
    fs::write(&src, b"a.wav").unwrap();
    assert!(lib.import(&src).is_err());
    assert_eq!(fs::read(&snapshot).unwrap(), damaged);
}
#[test]
fn keys_follow_source_not_display_name_and_cli_survives_restart() {
    let t = Tmp::new();
    for name in ["a", "b"] {
        let d = t.0.join(name);
        fs::create_dir(&d).unwrap();
        fs::write(d.join("Mix.m3u"), "#EXTM3U\nmissing.wav\nmissing.wav\n").unwrap();
    }
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_kakalist"))
            .env("KAKALIST_LIBRARY_DIR", t.0.join("private"))
            .args(args)
            .output()
            .unwrap()
    };
    let src = t.0.join("a/Mix.m3u");
    let a = run(&["library", "import", src.to_str().unwrap()]);
    assert!(a.status.success());
    let id = String::from_utf8(a.stdout)
        .unwrap()
        .split('\t')
        .next()
        .unwrap()
        .to_owned();
    assert!(
        run(&["library", "import", t.0.join("b/Mix.m3u").to_str().unwrap()])
            .status
            .success()
    );
    assert_eq!(
        String::from_utf8(run(&["library", "list"]).stdout)
            .unwrap()
            .lines()
            .count(),
        2
    );
    fs::remove_file(&src).unwrap();
    let show = run(&["library", "inspect", &id]);
    assert!(show.status.success());
    assert_eq!(String::from_utf8(show.stdout).unwrap().lines().count(), 2);
    let play = run(&["library", "play", &id]);
    assert!(!play.status.success());
    assert!(String::from_utf8(play.stderr).unwrap().contains("failed 2"));
}
#[cfg(unix)]
#[test]
fn rejects_unprivate_and_symlinks() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let t = Tmp::new();
    fs::set_permissions(&t.0, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(Library::open(t.0.clone()).is_err());
    let _l = library(&t.0);
    let link = t.0.join("link");
    symlink(t.0.join("private"), &link).unwrap();
    assert!(Library::open(link).is_err());
}

#[test]
fn readers_see_whole_snapshots_while_an_import_replaces_them() {
    let t = Tmp::new();
    let lib = library(&t.0);
    let src = t.0.join("mix.m3u");
    let initial = "a.wav\n".repeat(8);
    let next = "b.wav\n".repeat(32);
    fs::write(&src, &initial).unwrap();
    let id = lib.import(&src).unwrap().entry.id;
    {
        let started = std::sync::Barrier::new(2);
        let barrier = &started;
        std::thread::scope(|inner| {
            let read = inner.spawn(|| {
                barrier.wait();
                for _ in 0..160 {
                    let (e, l) = lib.load(&id).unwrap();
                    let expected = match e.tracks {
                        8 => "a.wav",
                        32 => "b.wav",
                        n => panic!("partial metadata: {n}"),
                    };
                    assert!(l.tracks().iter().all(|x| x.reference() == expected));
                }
            });
            barrier.wait();
            for i in 0..12 {
                fs::write(&src, if i % 2 == 0 { &next } else { &initial }).unwrap();
                lib.import(&src).unwrap();
            }
            read.join().unwrap();
        });
    }
}

#[test]
fn reversible_archive_preserves_duplicate_resume_after_restart_and_refuses_collision() {
    use kakalist_player::library::app_session::ApplicationSessionV1;
    let t = Tmp::new();
    let lib = library(&t.0);
    let src = t.0.join("mix.m3u");
    let audio = t.0.join("piece.wav");
    let room = t.0.join("Room.db");
    fs::write(&src, b"piece.wav\npiece.wav\npiece.wav\n").unwrap();
    fs::write(&audio, b"original controlled media").unwrap();
    fs::write(&room, b"untouched Room sentinel").unwrap();
    let id = lib.import(&src).unwrap().entry.id;
    let root = t.0.join("private");
    {
        let mut session = ApplicationSessionV1::start(&lib, &id, 2).unwrap();
        assert!(session.open(1, 12000));
        session.set_paused(1, true);
        session.observed(1, 3456).unwrap();
        assert!(lib.archive(&id).is_err());
        session.flush().unwrap();
    }
    let expected = fs::read(root.join(format!("{id}.kkl"))).unwrap();
    let run = |op: &str, value: Option<&str>| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_kakalist"));
        c.env("KAKALIST_LIBRARY_DIR", &root).args(["library", op]);
        if let Some(v) = value {
            c.arg(v);
        }
        c.output().unwrap()
    };
    assert!(run("archive", Some(&id)).status.success());
    assert!(lib.list().unwrap().entries.is_empty());
    assert!(!run("archive", Some(&id)).status.success());
    assert!(String::from_utf8(run("archived", None).stdout)
        .unwrap()
        .contains(&id));
    assert!(lib.import(&src).is_err());
    assert!(ApplicationSessionV1::restore(&lib).is_err());
    let active = root.join(format!("{id}.kkl"));
    fs::write(&active, b"conflicting copy").unwrap();
    assert!(!run("restore", Some(&id)).status.success());
    assert_eq!(fs::read(&active).unwrap(), b"conflicting copy");
    fs::remove_file(&active).unwrap();
    assert!(run("restore", Some(&id)).status.success());
    assert_eq!(expected, fs::read(active).unwrap());
    let session = ApplicationSessionV1::restore(&lib).unwrap();
    assert_eq!(session.index(), 2);
    let pos = session.resume_point().unwrap();
    assert_eq!(pos.position_ms, 3456);
    assert!(pos.paused);
    assert_eq!(fs::read(src).unwrap(), b"piece.wav\npiece.wav\npiece.wav\n");
    assert_eq!(fs::read(audio).unwrap(), b"original controlled media");
    assert_eq!(fs::read(room).unwrap(), b"untouched Room sentinel");
    assert!(lib.archive("../Room.db").is_err());
    assert!(lib.restore_archived("oops").is_err());
}

#[test]
fn archive_names_are_by_source_and_private_trash_rejects_links() {
    let t = Tmp::new();
    let lib = library(&t.0);
    let mut ids = vec![];
    for dir in ["east", "west"] {
        let d = t.0.join(dir);
        fs::create_dir(&d).unwrap();
        let src = d.join("Mix.m3u");
        fs::write(&src, "x\nx\n").unwrap();
        ids.push(lib.import(&src).unwrap().entry.id);
    }
    assert_ne!(ids[0], ids[1]);
    let root = t.0.join("private");
    let trash = root.join("archived-snapshots-v1");
    #[cfg(unix)]
    {
        let other = t.0.join("outsider");
        fs::create_dir(&other).unwrap();
        std::os::unix::fs::symlink(&other, &trash).unwrap();
        assert!(lib.archive(&ids[0]).is_err());
        assert_eq!(fs::read_dir(&other).unwrap().count(), 0);
        fs::remove_file(&trash).unwrap();
    }
    for id in &ids {
        lib.archive(id).unwrap();
    }
    assert_eq!(lib.archived().unwrap().entries.len(), 2);
    lib.restore_archived(&ids[1]).unwrap();
    assert_eq!(lib.list().unwrap().entries[0].id, ids[1]);
    assert_eq!(lib.archived().unwrap().entries[0].id, ids[0]);
    let archive = trash.join(format!("{}.kkl", ids[0]));
    let mut corrupt = fs::read(&archive).unwrap();
    corrupt[11] = 3;
    fs::write(&archive, &corrupt).unwrap();
    assert!(lib.restore_archived(&ids[0]).is_err());
    assert_eq!(fs::read(archive).unwrap(), corrupt);
}
