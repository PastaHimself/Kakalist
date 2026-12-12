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

// Separate, versioned account-operation ABI. Only ordinal positions and categorical integers.
#[allow(unsafe_code)]
#[no_mangle]
pub extern "system" fn Java_com_metrolist_shared_playlist_RustAccountPlaylistNative_evaluateV1<
    'a,
>(
    env: JNIEnv<'a>,
    _: JClass<'a>,
    op: i32,
    n: i32,
    args: jni::objects::JIntArray<'a>,
) -> jni::sys::jintArray {
    catch_unwind(AssertUnwindSafe(|| {
        let len = usize::try_from(env.get_array_length(&args).ok()?).ok()?;
        let n = usize::try_from(n).ok()?;
        if n > kakalist_player::playlist_edit::MAX || len > 2 * kakalist_player::playlist_edit::MAX
        {
            return None;
        }
        let mut a = vec![0; len];
        env.get_int_array_region(&args, 0, &mut a).ok()?;
        let out = match op {
            1 if n <= len => kakalist_player::playlist_edit::plan(&a[..n], &a[n..])?,
            2 if n == 0 && a.len() == 2 => {
                vec![kakalist_player::playlist_edit::acknowledged(a[0], a[1]) as i32]
            }
            3 if n == 0 && a.len() == 4 => {
                vec![kakalist_player::playlist_edit::current_refresh(&a) as i32]
            }
            _ => return None,
        };
        let ret = env.new_int_array(out.len() as i32).ok()?;
        env.set_int_array_region(&ret, 0, &out).ok()?;
        Some(ret.into_raw())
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

// Numeric decisions only. -1 requests the existing platform policy.
#[allow(unsafe_code)]
#[no_mangle]
pub extern "system" fn Java_com_metrolist_shared_scrobble_RustScrobbleNative_thresholdV1(
    _: JNIEnv,
    _: JClass,
    duration: i64,
    minimum: i32,
    fraction: f32,
    cap: i32,
) -> i64 {
    kakalist_player::scrobble_policy::threshold(duration, minimum, fraction, cap).unwrap_or(-1)
}
#[allow(unsafe_code)]
#[no_mangle]
pub extern "system" fn Java_com_metrolist_shared_scrobble_RustScrobbleNative_retryV1(
    _: JNIEnv,
    _: JClass,
    now: i64,
    attempt: i32,
    retry_after: i64,
    jitter_ms: i32,
) -> i64 {
    kakalist_player::scrobble_policy::retry(now, attempt, retry_after, jitter_ms).unwrap_or(-1)
}

#[allow(unsafe_code)]
#[no_mangle]
pub extern "system" fn Java_com_metrolist_shared_listentogether_RustRoomSync_driftV1(
    _: JNIEnv,
    _: JClass,
    current: i64,
    target: i64,
    flags: i32,
) -> i64 {
    if !(0..=3).contains(&flags) {
        return -1;
    }
    kakalist_player::room_sync::drift(current, target, flags & 1 != 0, flags & 2 != 0).unwrap_or(-1)
}
#[allow(unsafe_code)]
#[no_mangle]
pub extern "system" fn Java_com_metrolist_shared_listentogether_RustRoomSync_queueV1<'a>(
    env: JNIEnv<'a>,
    _: JClass<'a>,
    p: i32,
    l: i32,
    data: jni::objects::JIntArray<'a>,
) -> jni::sys::jintArray {
    catch_unwind(AssertUnwindSafe(|| {
        let n = usize::try_from(env.get_array_length(&data).ok()?).ok()?;
        let p = usize::try_from(p).ok()?;
        let l = usize::try_from(l).ok()?;
        if n > 3000 || p > 1000 || l > 1000 || p + l > n {
            return None;
        }
        let mut a = vec![0; n];
        env.get_int_array_region(&data, 0, &mut a).ok()?;
        let out = kakalist_player::room_sync::reconcile(&a[..p], &a[p..p + l], &a[p + l..])?;
        let result = env.new_int_array(out.len() as i32).ok()?;
        env.set_int_array_region(&result, 0, &out).ok()?;
        Some(result.into_raw())
    }))
    .ok()
    .flatten()
    .unwrap_or(ptr::null_mut())
}

/// Input contains only numeric frame sizes, control flags and playback timings. MIN means unavailable.
#[allow(unsafe_code)]
#[no_mangle]
pub extern "system" fn Java_com_metrolist_shared_cast_RustFcast_numericV1(
    _: JNIEnv,
    _: JClass,
    op: i32,
    value: i32,
    a: i64,
    b: i64,
    c: i64,
    d: i64,
) -> i64 {
    let result = match op {
        1 => kakalist_player::fcast::header(value),
        2 => kakalist_player::fcast::size(value),
        3 | 4 => kakalist_player::fcast::command(op - 2, value),
        5 => kakalist_player::fcast::status(value, a, b, c, d),
        _ => None,
    };
    result.map(i64::from).unwrap_or(i64::MIN)
}

mod offline_session;

// No process-global profile, hidden I/O, native pointers or provider identifiers across JNI.
#[allow(unsafe_code)]
#[no_mangle]
pub extern "system" fn Java_com_metrolist_shared_recommendations_RustRecommendationNative_classifyV1(
    _: JNIEnv,
    _: JClass,
    action: i32,
    origin: i32,
    end: i32,
    audible_ms: i64,
    duration_ms: i64,
) -> i32 {
    kakalist_player::recommend::wire::classify(action, origin, end, audible_ms, duration_ms)
}

#[allow(unsafe_code)]
#[no_mangle]
pub extern "system" fn Java_com_metrolist_shared_recommendations_RustRecommendationNative_rankV1<
    'local,
>(
    env: JNIEnv<'local>,
    _: JClass<'local>,
    input: jni::objects::JLongArray<'local>,
) -> jni::sys::jintArray {
    catch_unwind(AssertUnwindSafe(|| {
        let n = usize::try_from(env.get_array_length(&input).ok()?).ok()?;
        if n > kakalist_player::recommend::wire::MAX_WORDS {
            return None;
        }
        let mut words = vec![0; n];
        env.get_long_array_region(&input, 0, &mut words).ok()?;
        let out = kakalist_player::recommend::wire::rank_frame(&words)?;
        let reply = env.new_int_array(out.len() as i32).ok()?;
        env.set_int_array_region(&reply, 0, &out).ok()?;
        Some(reply.into_raw())
    }))
    .ok()
    .flatten()
    .unwrap_or(ptr::null_mut())
}
