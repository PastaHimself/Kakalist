//! Narrow Windows file operation not exposed by MSRV Rust std. No caller-owned pointers or handles.
#![cfg(windows)]
#![deny(unsafe_op_in_unsafe_fn)]
use std::{ffi::OsStr, io, os::windows::ffi::OsStrExt, path::Path};
use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_WRITE_THROUGH};
fn wide(p: &OsStr) -> io::Result<Vec<u16>> {
    let mut w: Vec<_> = p.encode_wide().collect();
    if w.contains(&0) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "embedded NUL"));
    }
    w.push(0);
    Ok(w)
}
/// No REPLACE_EXISTING and no COPY_ALLOWED: destination collision or volume change must fail and preserve both inputs.
pub fn rename_exclusive(from: &Path, to: &Path) -> io::Result<()> {
    let a = wide(from.as_os_str())?;
    let b = wide(to.as_os_str())?;
    // SAFETY: both NUL-terminated UTF-16 input arrays are initialized, immutable and outlive the synchronous call.
    if unsafe { MoveFileExW(a.as_ptr(), b.as_ptr(), MOVEFILE_WRITE_THROUGH) } == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}
