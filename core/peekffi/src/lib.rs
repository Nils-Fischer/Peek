//! C interface to the Peek renderers, linked into the Swift apps as a static
//! library (see `include/peek_core.h` and `scripts/build-core.sh`).

use std::ffi::{CStr, CString, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::null_mut;

/// An output image that the HTML links at `image_base` + `path`.
#[repr(C)]
pub struct PeekImage {
    pub path: *mut c_char,
    /// Static; not freed.
    pub mime: *const c_char,
    pub data: *mut u8,
    pub len: usize,
}

/// Exactly one of `html` and `error` is non-null. Free with
/// [`peek_free_result`].
#[repr(C)]
pub struct PeekRenderResult {
    pub html: *mut c_char,
    pub error: *mut c_char,
    pub images: *mut PeekImage,
    pub image_count: usize,
}

/// Render a file (`bytes`, `len` bytes, named `name`) to an HTML document.
///
/// # Safety
/// `bytes` must point to `len` readable bytes. `name`, `asset_base` and
/// `image_base` must be null or valid NUL-terminated UTF-8 strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn peek_render_file(
    bytes: *const u8,
    len: usize,
    name: *const c_char,
    asset_base: *const c_char,
    image_base: *const c_char,
    remote_images: bool,
) -> PeekRenderResult {
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        let bytes = if bytes.is_null() {
            &[][..]
        } else {
            // SAFETY: caller guarantees `len` readable bytes at `bytes`.
            unsafe { std::slice::from_raw_parts(bytes, len) }
        };
        // SAFETY: caller guarantees null or a valid C string.
        let name = unsafe { opt_string(name) }.unwrap_or_default();
        let opts = nbhtml::Options {
            // SAFETY: caller guarantees null or valid C strings.
            asset_base: unsafe { opt_string(asset_base) },
            image_base: unsafe { opt_string(image_base) },
            title: None,
            remote_images,
            notify: false,
        };
        nbhtml::render_file(&name, bytes, &opts).map_err(|e| e.to_string())
    }));

    let failure = |msg: String| PeekRenderResult {
        html: null_mut(),
        error: c_string(msg),
        images: null_mut(),
        image_count: 0,
    };
    match outcome {
        Ok(Ok(rendered)) => {
            let images: Box<[PeekImage]> = rendered
                .images
                .into_iter()
                .map(|image| {
                    let data = Box::into_raw(image.data.into_boxed_slice());
                    PeekImage {
                        path: c_string(image.path),
                        mime: static_mime(image.mime).as_ptr(),
                        len: data.len(),
                        data: data.cast(),
                    }
                })
                .collect();
            let image_count = images.len();
            PeekRenderResult {
                html: c_string(rendered.html),
                error: null_mut(),
                images: Box::into_raw(images).cast(),
                image_count,
            }
        }
        Ok(Err(msg)) => failure(msg),
        Err(_) => failure("internal error while rendering".into()),
    }
}

/// Free everything in a result from [`peek_render_file`].
///
/// # Safety
/// `result` must come from this library and be freed only once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn peek_free_result(result: PeekRenderResult) {
    // SAFETY: every pointer below came from `into_raw` in this library.
    unsafe {
        free_string(result.html);
        free_string(result.error);
        if !result.images.is_null() {
            let images = Box::from_raw(std::ptr::slice_from_raw_parts_mut(result.images, result.image_count));
            for image in images.iter() {
                free_string(image.path);
                drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(image.data, image.len)));
            }
        }
    }
}

unsafe fn free_string(s: *mut c_char) {
    if !s.is_null() {
        // SAFETY: `s` came from `CString::into_raw` in this library.
        drop(unsafe { CString::from_raw(s) });
    }
}

fn static_mime(mime: &str) -> &'static CStr {
    match mime {
        "image/png" => c"image/png",
        "image/jpeg" => c"image/jpeg",
        "image/gif" => c"image/gif",
        "image/webp" => c"image/webp",
        "image/svg+xml" => c"image/svg+xml",
        _ => c"application/octet-stream",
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
