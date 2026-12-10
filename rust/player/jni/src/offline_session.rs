//! JNI owns its input/output byte arrays; session handles are integer table keys.
use jni::{
    objects::{JByteArray, JClass},
    sys::jbyteArray,
    JNIEnv,
};
use kakalist_player::private_session::event;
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
