//! Minimal C-compatible bridge to Thomas's original Rust routines.
//! No networking, file selection or platform UI in this layer.
use std::{panic::{catch_unwind, AssertUnwindSafe}, ptr, slice, str};

const MAX_INPUT: usize = 64 * 1024 * 1024;
const INVALID: isize = -1;
const UTF8: isize = -2;
const FAILED: isize = -3;

// Contract: caller provides readable/writable regions of the claimed lengths.
// A null output (or insufficient capacity) queries the required byte length;
// no bytes are written. There is no NUL terminator and no cross-ABI allocation.
unsafe fn input<'a>(p: *const u8, len: usize) -> Result<&'a [u8], isize> {
    if len > MAX_INPUT || (p.is_null() && len != 0) { return Err(INVALID); }
    if len == 0 { return Ok(&[]); }
    Ok(unsafe { slice::from_raw_parts(p, len) })
}
unsafe fn output(value: &[u8], p: *mut u8, cap: usize) -> isize {
    if !p.is_null() && cap >= value.len() && !value.is_empty() {
        unsafe { ptr::copy_nonoverlapping(value.as_ptr(), p, value.len()) };
    }
    value.len() as isize
}

/// # Safety
/// Input and output must obey the buffer contract in mobile/jwvd_core.h.
#[no_mangle]
pub unsafe extern "C" fn jwvd_vtt_to_srt(p: *const u8, len: usize, out: *mut u8, cap: usize) -> isize {
    catch_unwind(AssertUnwindSafe(|| {
        let bytes = match unsafe { input(p, len) } { Ok(v) => v, Err(e) => return e };
        let text = match str::from_utf8(bytes) { Ok(v) => v, Err(_) => return UTF8 };
        let converted = crate::subs::vtt_to_srt(text);
        unsafe { output(converted.as_bytes(), out, cap) }
    })).unwrap_or(FAILED)
}

/// # Safety
/// Input and output must obey the buffer contract in mobile/jwvd_core.h.
#[no_mangle]
pub unsafe extern "C" fn jwvd_md5_bytes(p: *const u8, len: usize, out: *mut u8, cap: usize) -> isize {
    catch_unwind(AssertUnwindSafe(|| {
        let bytes = match unsafe { input(p, len) } { Ok(v) => v, Err(e) => return e };
        match crate::md5::hex(bytes) { Ok(v) => unsafe { output(v.as_bytes(), out, cap) }, Err(_) => FAILED }
    })).unwrap_or(FAILED)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn md5_buffer_contract() {
        let text = b"abc";
        let mut out = [0xAAu8; 32];
        unsafe {
            assert_eq!(jwvd_md5_bytes(text.as_ptr(), text.len(), ptr::null_mut(), 0), 32);
            assert_eq!(jwvd_md5_bytes(text.as_ptr(), text.len(), out.as_mut_ptr(), 31), 32);
            assert_eq!(out, [0xAA; 32]);
            assert_eq!(jwvd_md5_bytes(text.as_ptr(), text.len(), out.as_mut_ptr(), 32), 32);
            assert_eq!(&out, b"900150983cd24fb0d6963f7d28e17f72");
            assert_eq!(jwvd_md5_bytes(ptr::null(), 0, out.as_mut_ptr(), 32), 32);
            assert_eq!(&out, b"d41d8cd98f00b204e9800998ecf8427e");
        }
    }
    #[test]
    fn invalid_arguments() {
        unsafe {
            assert_eq!(jwvd_md5_bytes(ptr::null(), 1, ptr::null_mut(), 0), INVALID);
            assert_eq!(jwvd_md5_bytes(ptr::null(), MAX_INPUT + 1, ptr::null_mut(), 0), INVALID);
            assert_eq!(jwvd_vtt_to_srt([0xffu8].as_ptr(), 1, ptr::null_mut(), 0), UTF8);
        }
    }
    #[test]
    fn vtt_matches_original() {
        let text = "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nÉpreuve\n";
        let expected = crate::subs::vtt_to_srt(text);
        unsafe {
            let n = jwvd_vtt_to_srt(text.as_ptr(), text.len(), ptr::null_mut(), 0);
            assert_eq!(n as usize, expected.len());
            let mut out = vec![0u8; n as usize];
            assert_eq!(jwvd_vtt_to_srt(text.as_ptr(), text.len(), out.as_mut_ptr(), out.len()), n);
            assert_eq!(out, expected.as_bytes());
        }
    }
}
