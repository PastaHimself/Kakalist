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
    mut env: JNIEnv<'a>,
    _: JClass<'a>,
    data: JByteArray<'a>,
) -> jbyteArray {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if env.get_array_length(&data).ok()? > 8192 {
            return None;
        }
        let b = env.convert_byte_array(data).ok()?;
        let r = if b.starts_with(b"related1\n") {
            // Kotlin runInterruptible sets this flag when the dialog is closed.
            // Avoid clearing it or performing any Java calls for player events.
            let worker = env
                .call_static_method(
                    "java/lang/Thread",
                    "currentThread",
                    "()Ljava/lang/Thread;",
                    &[],
                )
                .ok()?
                .l()
                .ok()?;
            kakalist_player::private_session::event_cancellable(&b, || {
                env.call_method(&worker, "isInterrupted", "()Z", &[])
                    .and_then(|v| v.z())
                    .unwrap_or(true)
            })?
        } else {
            event(&b)?
        };
        Some(env.byte_array_from_slice(&r).ok()?.into_raw())
    }))
    .ok()
    .flatten()
    .unwrap_or(std::ptr::null_mut())
}
