//! C interface to the Peek renderers, linked into the Swift apps as a static
//! library (see `include/peek_core.h` and `scripts/build-core.sh`).

use std::ffi::{CStr, CString, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Exactly one field is non-null. Free both with [`peek_free_string`].
#[repr(C)]
pub struct PeekRenderResult {
    pub html: *mut c_char,
    pub error: *mut c_char,
}

/// Render notebook JSON (`json`, `len` bytes) to an HTML document.
///
/// # Safety
/// `json` must point to `len` readable bytes. `asset_base` and `title` must be
/// null or valid NUL-terminated UTF-8 strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn peek_render_notebook(
    json: *const u8,
    len: usize,
    asset_base: *const c_char,
    title: *const c_char,
    remote_images: bool,
) -> PeekRenderResult {
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        let bytes = if json.is_null() {
            &[][..]
        } else {
            // SAFETY: caller guarantees `len` readable bytes at `json`.
            unsafe { std::slice::from_raw_parts(json, len) }
        };
        let text = std::str::from_utf8(bytes).map_err(|e| format!("not UTF-8: {e}"))?;
        let opts = nbhtml::Options {
            // SAFETY: caller guarantees null or valid C strings.
            asset_base: unsafe { opt_string(asset_base) },
            title: unsafe { opt_string(title) },
            remote_images,
        };
        nbhtml::render_notebook(text, &opts).map_err(|e| e.to_string())
    }));

    match outcome {
        Ok(Ok(html)) => PeekRenderResult { html: c_string(html), error: std::ptr::null_mut() },
        Ok(Err(msg)) => PeekRenderResult { html: std::ptr::null_mut(), error: c_string(msg) },
        Err(_) => PeekRenderResult {
            html: std::ptr::null_mut(),
            error: c_string("internal error while rendering".into()),
        },
    }
}

/// Free a string returned by this library. Null is a no-op.
///
/// # Safety
/// `s` must be null or a pointer returned by this library, freed only once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn peek_free_string(s: *mut c_char) {
    if !s.is_null() {
        // SAFETY: `s` came from `CString::into_raw` in this library.
        drop(unsafe { CString::from_raw(s) });
    }
}

unsafe fn opt_string(p: *const c_char) -> Option<String> {
    if p.is_null() {
        return None;
    }
    // SAFETY: caller guarantees a valid NUL-terminated string.
    Some(unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned())
}

fn c_string(s: String) -> *mut c_char {
    // Notebooks may contain U+0000; C strings cannot.
    let s = if s.contains('\0') { s.replace('\0', "\u{fffd}") } else { s };
    CString::new(s).expect("NULs removed").into_raw()
}
