//! Only this isolated module touches C pointers. Inputs and outputs are bounded; Rust storage never uses a C allocator.
#![deny(unsafe_op_in_unsafe_fn)]
use kakalist_player::bounded_playlist::{parse, ParseError, INPUT};
use std::{
    panic::{catch_unwind, AssertUnwindSafe},
    ptr, slice,
};
#[repr(C)]
pub struct Reply {
    pub data: *const u8,
    pub len: usize,
}
#[no_mangle]
pub extern "C" fn kakalist_playlist_abi_version() -> u32 {
    1
}
/// # Safety
/// out must be aligned, writable, exclusive and initially empty; non-null src must remain readable
/// for len bytes for the duration of the call and not overlap out. Caller must observe the header's ownership contract.
#[no_mangle]
pub unsafe extern "C" fn kakalist_playlist_parse_v1(
    src: *const u8,
    len: usize,
    out: *mut Reply,
) -> u32 {
    if out.is_null() || (src.is_null() && len != 0) {
        return 1;
    }
    if len > INPUT {
        return 2;
    }
    // SAFETY: the caller owns a valid, aligned, initialized slot for this call.
    let r = unsafe { &mut *out };
    if !r.data.is_null() || r.len != 0 {
        return 1;
    }
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: src is non-null for nonempty input, bounded above, and readable by the C contract.
        let data = if len == 0 {
            &[][..]
        } else {
            unsafe { slice::from_raw_parts(src, len) }
        };
        let encoded = match parse(data) {
            Ok(bytes) => bytes,
            Err(ParseError::Limit) => return 2,
            Err(ParseError::Invalid) => return 3,
        };
        let boxed = encoded.into_boxed_slice();
        let n = boxed.len();
        let raw = Box::into_raw(boxed);
        r.data = raw as *mut u8;
        r.len = n;
        0
    }))
    .unwrap_or(4)
}
/// # Safety
/// The slot must be null, empty, or exactly one unmodified result from this same library, not copied or previously released elsewhere.
#[no_mangle]
pub unsafe extern "C" fn kakalist_playlist_free_v1(out: *mut Reply) {
    if out.is_null() {
        return;
    }
    // SAFETY: valid writable ownership slot as specified.
    let r = unsafe { &mut *out };
    let raw = r.data;
    let n = r.len;
    r.data = ptr::null();
    r.len = 0;
    if !raw.is_null() {
        // SAFETY: sole allocation was created by Box::into_raw on a boxed slice of exactly n bytes.
        unsafe {
            drop(Box::from_raw(ptr::slice_from_raw_parts_mut(
                raw as *mut u8,
                n,
            )))
        }
    }
}

/// # Safety
/// src is readable for `len`; dst is writable for at least 8192 bytes; written is aligned and writable.
/// All three must be disjoint and valid for this invocation. No pointers survive the call.
#[no_mangle]
pub unsafe extern "C" fn kakalist_offline_session_v1(
    src: *const u8,
    len: usize,
    dst: *mut u8,
    capacity: usize,
    written: *mut usize,
) -> u32 {
    if written.is_null() || src.is_null() || dst.is_null() {
        return 1;
    }
    // SAFETY: exclusive, aligned caller-owned length slot.
    unsafe { *written = 0 }
    if len == 0 || len > 8192 || capacity < 8192 {
        return 2;
    }
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: input valid and bounds checked; output is always constrained independently of caller's capacity.
        let q = unsafe { slice::from_raw_parts(src, len) };
        let Some(r) = kakalist_player::private_session::event(q) else {
            return 3;
        };
        if r.len() > 8192 {
            return 4;
        }
        // SAFETY: allocation is not visible to caller and cannot alias output; output and length are distinct.
        unsafe {
            ptr::copy_nonoverlapping(r.as_ptr(), dst, r.len());
            *written = r.len();
        }
        0
    }))
    .unwrap_or(4)
}
