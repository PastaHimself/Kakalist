//! Bundled app-only protocol: numeric IDs are table keys, never native pointers.
//! All paths are canonical children of the caller's dedicated private root.
use jni::{
    objects::{JByteArray, JClass},
    sys::jbyteArray,
    JNIEnv,
};
use kakalist_player::library::{app_session::ApplicationSessionV1 as Session, Library};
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
fn event(frame: &[u8]) -> Option<Vec<u8>> {
    if frame.len() > 8192 {
        return None;
    }
    let text = std::str::from_utf8(frame).ok()?;
    if !text.is_ascii() || text.bytes().any(|c| c < 32 && c != b'\n') {
        return None;
    }
    let a: Vec<_> = text.split('\n').collect();
    let mut tbl = HANDLES.get_or_init(Default::default).lock().ok()?;
    let reply = match a.as_slice() {
        ["start", path, idx, manifest] | ["restore", path, idx, manifest] => {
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
#[allow(unsafe_code)]
#[no_mangle]
pub extern "system" fn Java_com_metrolist_shared_playlistimport_RustOfflineSessionNative_requestV1<
    'a,
>(
    env: JNIEnv<'a>,
    _: JClass<'a>,
    data: JByteArray<'a>,
) -> jbyteArray {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if env.get_array_length(&data).ok()? > 8192 {
            return None;
        }
        let b = env.convert_byte_array(data).ok()?;
        let r = event(&b)?;
        Some(env.byte_array_from_slice(&r).ok()?.into_raw())
    }))
    .ok()
    .flatten()
    .unwrap_or(std::ptr::null_mut())
}

#[cfg(test)]
mod tests {
    use super::*;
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
