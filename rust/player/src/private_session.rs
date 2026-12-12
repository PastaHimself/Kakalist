//! Private offline sessions shared by bounded Android JNI and Apple C hosts.
use crate::library::{app_session::ApplicationSessionV1 as Session, Library};
use std::{
    collections::HashMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};
struct Owned {
    core: Session,
}
#[derive(Default)]
struct Handles {
    next: u64,
    active: HashMap<u64, Owned>,
}
static HANDLES: OnceLock<Mutex<Handles>> = OnceLock::new();
fn dir(path: &str) -> Option<PathBuf> {
    let p = Path::new(path);
    if !p.is_absolute()
        || path.len() > 2048
        || p.file_name()?.to_str()? != "kakalist-offline-v1"
        || p.canonicalize().ok()? != p
    {
        return None;
    }
    let m = fs::symlink_metadata(p).ok()?;
    if !m.is_dir() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if m.permissions().mode() & 0o077 != 0 {
            return None;
        }
    }
    Some(p.to_owned())
}
fn audio_name(s: &str) -> bool {
    s.is_ascii()
        && s.len() == 68
        && s.ends_with(".wav")
        && s[..64]
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
fn validate(p: &Path, root: &Path) -> Option<String> {
    let name = p.file_name()?.to_str()?;
    if !audio_name(name) || p != root.join("media").join(name) || p.canonicalize().ok()? != p {
        return None;
    }
    if !fs::symlink_metadata(p).ok()?.file_type().is_file() {
        return None;
    }
    let mut f = fs::File::open(p).ok()?;
    if !(44..=32 * 1024 * 1024).contains(&f.metadata().ok()?.len()) {
        return None;
    }
    let mut h = [0u8; 12];
    f.read_exact(&mut h).ok()?;
    if &h[..4] != b"RIFF" || &h[8..] != b"WAVE" {
        return None;
    }
    Some(name.to_owned())
}
fn snapshot_id(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
fn snapshots(path: &str, after: &str) -> Option<String> {
    let root = dir(path)?;
    let lib = Library::open_existing(root.clone()).ok()?;
    if !after.is_empty() && !snapshot_id(after) {
        return None;
    }
    let mut entries = lib.list_bounded(1024).ok()?;
    if !entries.warnings.is_empty() {
        return None;
    }
    entries.entries.sort_by(|a, b| a.id.cmp(&b.id));
    let eligible = entries
        .entries
        .into_iter()
        .filter(|e| {
            e.source.parent() == Some(root.join("media").as_path())
                && (1..=48).contains(&e.tracks)
                && e.id.as_str() > after
        })
        .take(25)
        .collect::<Vec<_>>();
    let mut r = format!("lists1 {}", u8::from(eligible.len() > 24));
    for e in eligible.iter().take(24) {
        r.push_str(&format!("\n{} {}", e.id, e.tracks));
    }
    Some(r)
}
fn preview(path: &str, id: &str) -> Option<String> {
    if !snapshot_id(id) {
        return None;
    }
    let root = dir(path)?;
    let lib = Library::open_existing(root.clone()).ok()?;
    let (entry, list) = lib.load(id).ok()?;
    if entry.source.parent() != Some(root.join("media").as_path())
        || !(1..=48).contains(&list.tracks().len())
    {
        return None;
    }
    let mut r = String::from("rows1");
    let mut refs = Vec::<&str>::new();
    for (i, t) in list.tracks().iter().enumerate() {
        let name = t.reference();
        if !audio_name(name) {
            return None;
        }
        let group = refs.iter().position(|s| *s == name).unwrap_or(i);
        refs.push(name);
        let ok = validate(&root.join("media").join(name), &root).is_some();
        r.push_str(&format!("\n{i} {group} {}", u8::from(ok)));
    }
    Some(r)
}
mod related;

pub fn event(frame: &[u8]) -> Option<Vec<u8>> {
    event_cancellable(frame, || false)
}

/// JNI supplies the worker's interrupt status only for opt-in related reads.
/// Neither related operation takes the playback session/transport lock.
pub fn event_cancellable(frame: &[u8], mut cancelled: impl FnMut() -> bool) -> Option<Vec<u8>> {
    if frame.len() > 8192 {
        return None;
    }
    let text = std::str::from_utf8(frame).ok()?;
    if !text.is_ascii() || text.bytes().any(|c| c < 32 && c != b'\n') {
        return None;
    }
    let a: Vec<_> = text.split('\n').collect();
    match a.as_slice() {
        ["lists1", p, after] => return snapshots(p, after).map(String::into_bytes),
        ["rows1", p, id] => return preview(p, id).map(String::into_bytes),
        ["related1", p, id, seed] => {
            return related::find(p, id, seed.parse().ok()?, &mut cancelled).map(String::into_bytes)
        }
        ["relatedCheck1", p, id, seed, other, index, proof] => {
            return related::check(p, id, seed.parse().ok()?, other, index.parse().ok()?, proof)
                .then(|| b"ok".to_vec())
        }
        _ => (),
    }
    let mut tbl = HANDLES.get_or_init(Default::default).lock().ok()?;
    let reply = match a.as_slice() {
        ["start", path, idx, manifest]
        | ["restore", path, idx, manifest]
        | ["saved1", path, idx, manifest] => {
            let restore = a[0] == "restore";
            if tbl.active.len() >= 4 {
                return None;
            }
            let root = dir(path)?;
            let lib = Library::open_existing(root.clone()).ok()?;
            let core = if restore {
                if !idx.is_empty() || !manifest.is_empty() {
                    return None;
                }
                Session::restore(&lib).ok()?
            } else if a[0] == "saved1" {
                if !snapshot_id(manifest) {
                    return None;
                }
                Session::start(&lib, manifest, idx.parse().ok()?).ok()?
            } else {
                let mp = root.join("media").join(manifest);
                if manifest.len() != 36
                    || !manifest.ends_with(".m3u")
                    || !manifest[..32].bytes().all(|b| b.is_ascii_hexdigit())
                    || mp.canonicalize().ok()? != mp
                    || !fs::symlink_metadata(&mp).ok()?.file_type().is_file()
                    || fs::metadata(&mp).ok()?.len() > 4200
                {
                    return None;
                }
                let data = fs::read_to_string(&mp).ok()?;
                let refs: Vec<_> = data.lines().collect();
                if idx.parse::<usize>().ok()? >= refs.len()
                    || refs.is_empty()
                    || refs.len() > 48
                    || !refs.iter().all(|s| {
                        audio_name(s) && validate(&root.join("media").join(s), &root).is_some()
                    })
                {
                    return None;
                }
                let id = lib.import(&mp).ok()?.entry.id;
                Session::start(&lib, &id, idx.parse().ok()?).ok()?
            };
            if core.count() > 48 {
                return None;
            }
            let mut names = Vec::new();
            for n in 0..core.count() {
                names.push(validate(&core.media_at(n).ok()?, &root)?)
            }
            let r = core.resume_point();
            let handle = tbl.next.checked_add(1)?;
            tbl.next = handle;
            let result = format!(
                "v1 {handle} {} {} {} {} {} {} {}\n{}",
                core.index(),
                core.count(),
                core.generation(),
                r.map_or(0, |x| x.position_ms),
                r.map_or(0, |x| x.duration_ms),
                r.map_or(0, |x| u8::from(x.paused)),
                core.playlist_id(),
                names.join("\n")
            );
            tbl.active.insert(handle, Owned { core });
            result
        }
        ["close", h] => {
            let mut owned = tbl.active.remove(&h.parse::<u64>().ok()?)?;
            owned.core.flush().ok()?;
            "ok".to_owned()
        }
        [op, h, g, x, y] => {
            let owned = tbl.active.get_mut(&h.parse::<u64>().ok()?)?;
            let s = &mut owned.core;
            let g = g.parse().ok()?;
            if g != s.generation() {
                return None;
            }
            match *op {
                "open" if y.is_empty() => {
                    if !s.open(g, x.parse().ok()?) {
                        return None;
                    }
                }
                "sample" if *y == "1" || *y == "0" => {
                    s.set_paused(g, *y == "1");
                    s.observed(g, x.parse().ok()?).ok()?;
                }
                "select" if y.is_empty() => {
                    let n: usize = x.parse().ok()?;
                    if n >= s.count() || !s.jump(n as i32 - s.index() as i32) {
                        return None;
                    }
                }
                _ => return None,
            }
            format!("ok {}", s.generation())
        }
        _ => return None,
    };
    Some(reply.into_bytes())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[cfg(unix)]
    fn mobile_browse_pages_are_stable_private_and_do_not_need_source_playlists() {
        use std::{
            os::unix::fs::PermissionsExt,
            time::{SystemTime, UNIX_EPOCH},
        };
        let tmp = std::env::temp_dir().join(format!(
            "kakalist-mobile-cards-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let root = tmp.join("kakalist-offline-v1");
        let media = root.join("media");
        fs::create_dir_all(&media).unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        let root = root.canonicalize().unwrap();
        let root_s = root.to_str().unwrap();
        let lib = Library::open_existing(root.clone()).unwrap();
        let name = format!("{}.wav", "a".repeat(64));
        let mut header = [0u8; 44];
        header[..4].copy_from_slice(b"RIFF");
        header[8..12].copy_from_slice(b"WAVE");
        fs::write(media.join(&name), header).unwrap();
        let mut ids = Vec::new();
        for i in 0..26 {
            let p = media.join(format!("{i:032x}.m3u"));
            fs::write(&p, format!("{name}\n{name}\n")).unwrap();
            ids.push(lib.import(&p).unwrap().entry.id);
            fs::remove_file(p).unwrap();
        }
        ids.sort();
        let page = snapshots(root_s, "").unwrap();
        assert_eq!(page.lines().next(), Some("lists1 1"));
        assert_eq!(page.lines().count(), 25);
        assert_eq!(page.lines().last().unwrap(), format!("{} 2", ids[23]));
        let last = snapshots(root_s, &ids[23]).unwrap();
        assert_eq!(last, format!("lists1 0\n{} 2\n{} 2", ids[24], ids[25]));
        assert_eq!(preview(root_s, &ids[0]).unwrap(), "rows1\n0 0 1\n1 0 1");
        fs::remove_file(media.join(&name)).unwrap();
        assert_eq!(preview(root_s, &ids[0]).unwrap(), "rows1\n0 0 0\n1 0 0");
        assert!(snapshots(root_s, "../no").is_none() && preview(root_s, "../no").is_none());
        assert!(!root.join("player-session-v1").exists());
        fs::remove_dir_all(tmp).unwrap();
    }
    #[test]
    fn rejects_malformed_name_and_frame_without_poisoning_the_table() {
        for s in ["", "x.wav", "../secret.wav", &("x".repeat(63) + "éabc")] {
            assert!(!audio_name(s))
        }
        assert!(!audio_name(&("é".repeat(32) + ".wav")));
        assert!(audio_name(&("a".repeat(64) + ".wav")));
        for b in [&b"nope"[..], &b"sample\n1\n1\n42\n1"[..], &[0; 8193][..]] {
            assert!(event(b).is_none())
        }
    }
}
