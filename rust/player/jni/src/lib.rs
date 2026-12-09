//! JVM owns both byte arrays; Rust owns and drops all temporary storage. No pointers escape to Kotlin.
#![deny(unsafe_code)]
use jni::{
    objects::{JByteArray, JClass},
    sys::jbyteArray,
    JNIEnv,
};
use kakalist_player::bounded_playlist::{parse, INPUT};
use std::{
    panic::{catch_unwind, AssertUnwindSafe},
    ptr,
};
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
// Borrowed occurrence positions only. Never accepts media IDs, metadata, paths, account data or handles.
#[allow(unsafe_code)]
#[no_mangle]
pub extern "system" fn Java_com_metrolist_shared_playback_RustQueueNative_planV1<'local>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
    op: i32,
    n: i32,
    selected: i32,
    input: jni::objects::JIntArray<'local>,
) -> jni::sys::jintArray {
    catch_unwind(AssertUnwindSafe(|| {
        let length = usize::try_from(env.get_array_length(&input).ok()?).ok()?;
        if length > kakalist_player::queue_edit::MAX + 2 {
            return None;
        }
        let mut args = vec![0; length];
        env.get_int_array_region(&input, 0, &mut args).ok()?;
        let result = kakalist_player::queue_edit::plan(op, n, selected, &args)?;
        let reply = env.new_int_array(result.len() as i32).ok()?;
        env.set_int_array_region(&reply, 0, &result).ok()?;
        Some(reply.into_raw())
    }))
    .ok()
    .flatten()
    .unwrap_or(ptr::null_mut())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_oversize_and_keeps_reply_bounded() {
        assert!(parse(&vec![0; INPUT + 1]).is_err());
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
