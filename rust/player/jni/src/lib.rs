//! JVM owns both byte arrays; Rust owns and drops all temporary storage. No pointers escape to Kotlin.
#![deny(unsafe_code)]
use jni::{
    objects::{JByteArray, JClass},
    sys::jbyteArray,
    JNIEnv,
};
use kakalist_player::{playlist::Playlist, wire::write_playlist};
use std::{
    io::{self, Write},
    panic::{catch_unwind, AssertUnwindSafe},
    ptr,
};
const INPUT: usize = 4 * 1024 * 1024;
const OUTPUT: usize = 8 * 1024 * 1024;
struct Reply(Vec<u8>);
impl Write for Reply {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        if b.len() > OUTPUT.saturating_sub(self.0.len()) {
            return Err(io::Error::other("reply exceeds native limit"));
        }
        self.0.extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
fn parse(src: &[u8]) -> io::Result<Vec<u8>> {
    if src.len() > INPUT {
        return Err(io::Error::other("playlist exceeds native limit"));
    }
    let list = Playlist::read(src)?;
    let mut reply = Reply(vec![]);
    write_playlist(&mut reply, &list)?;
    Ok(reply.0)
}
// Only the stable export-name attribute requires this exception; no unsafe blocks, pointers or JVM buffers are dereferenced here.
#[allow(unsafe_code)]
#[no_mangle]
pub extern "system" fn Java_com_metrolist_shared_playlistimport_RustPlaylistNative_parseV1<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    src: JByteArray<'local>,
) -> jbyteArray {
    let run = catch_unwind(AssertUnwindSafe(|| -> Result<jbyteArray, &'static str> {
        if env
            .get_array_length(&src)
            .map_err(|_| "input array unavailable")? as usize
            > INPUT
        {
            return Err("playlist exceeds native limit");
        }
        let bytes = env
            .convert_byte_array(src)
            .map_err(|_| "cannot read input array")?;
        let result = parse(&bytes).map_err(|_| "unsupported or oversized native playlist")?;
        Ok(env
            .byte_array_from_slice(&result)
            .map_err(|_| "cannot allocate reply")?
            .into_raw())
    }));
    match run {
        Ok(Ok(reply)) => reply,
        other => {
            if matches!(env.exception_check(), Ok(false)) {
                let (class, msg) = match other {
                    Ok(Err(msg)) => ("java/lang/IllegalArgumentException", msg),
                    _ => ("java/lang/IllegalStateException", "native playlist failure"),
                };
                let _ = env.throw_new(class, msg);
            }
            ptr::null_mut()
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_oversize_and_keeps_reply_bounded() {
        assert!(parse(&vec![0; INPUT + 1]).is_err());
        let mut b = Reply(vec![0; OUTPUT]);
        assert!(b.write_all(&[1]).is_err());
        assert_eq!(b.0.len(), OUTPUT);
    }
    #[test]
    fn preserves_markers_and_order() {
        let p =
            parse("#EXTM3U\n#METROLIST:TITLE-ONLY\n#EXTINF:1,🎵 - 曲\na.ogg\na.ogg\n".as_bytes())
                .unwrap();
        assert_eq!(&p[..8], b"KKM3U\x01\r\n");
        assert_eq!(u32::from_be_bytes(p[8..12].try_into().unwrap()), 2);
        assert!(p
            .windows("🎵 - 曲".len())
            .any(|b| b == "🎵 - 曲".as_bytes()));
    }
}
