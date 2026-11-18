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

/// Exactly one of `html` and `error` is non-null, except at the end of a
/// stream. Free with [`peek_free_result`].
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
        // SAFETY: the caller's guarantees.
        let (name, bytes, opts) = unsafe { args(bytes, len, name, asset_base, image_base, remote_images) };
        nbhtml::render_file(&name, bytes, &opts).map_err(|e| e.to_string())
    }));
    match outcome {
        Ok(Ok(rendered)) => result(rendered.html, rendered.images),
        Ok(Err(msg)) => failure(msg),
        Err(_) => failure("internal error while rendering".into()),
    }
}

/// Source lines and colours for a thumbnail. Returns null if there is no
/// source to show. Free the JSON with [`peek_free_string`].
///
/// # Safety
/// `bytes` must point to `len` readable bytes. `name` must be null or a valid
/// NUL-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn peek_thumbnail_json(bytes: *const u8, len: usize, name: *const c_char) -> *mut c_char {
    if bytes.is_null() {
        return null_mut();
    }
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller's guarantees.
        let bytes = unsafe { std::slice::from_raw_parts(bytes, len) };
        let name = unsafe { opt_string(name) }.unwrap_or_default();
        nbhtml::thumbnail_json(&name, bytes)
    }));
    outcome.ok().flatten().map_or(null_mut(), c_string)
}

/// # Safety
/// As for [`peek_render_file`]; the slice lives as long as `bytes`.
unsafe fn args<'a>(
    bytes: *const u8,
    len: usize,
    name: *const c_char,
    asset_base: *const c_char,
    image_base: *const c_char,
    remote_images: bool,
) -> (String, &'a [u8], nbhtml::Options) {
    let bytes = if bytes.is_null() {
        &[][..]
    } else {
        // SAFETY: caller guarantees `len` readable bytes at `bytes`.
        unsafe { std::slice::from_raw_parts(bytes, len) }
    };
    // SAFETY: caller guarantees null or valid C strings.
    let name = unsafe { opt_string(name) }.unwrap_or_default();
    let opts = nbhtml::Options {
        // SAFETY: caller guarantees null or valid C strings.
        asset_base: unsafe { opt_string(asset_base) },
        image_base: unsafe { opt_string(image_base) },
        title: None,
        remote_images,
        notify: None,
    };
    (name, bytes, opts)
}

fn result(html: String, images: Vec<nbhtml::Image>) -> PeekRenderResult {
    let images: Box<[PeekImage]> = images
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
    PeekRenderResult { html: c_string(html), error: null_mut(), images: Box::into_raw(images).cast(), image_count }
}

fn failure(msg: String) -> PeekRenderResult {
    PeekRenderResult { html: null_mut(), error: c_string(msg), images: null_mut(), image_count: 0 }
}

/// A file rendered in parts (`nbhtml::Stream`). Opaque to C.
pub struct PeekStream(nbhtml::Stream);

/// Exactly one of `stream` and `error` is non-null.
#[repr(C)]
pub struct PeekStreamStart {
    pub stream: *mut PeekStream,
    pub error: *mut c_char,
}

/// Start rendering a file in parts. Parse errors come here; the work for
/// each part is done by [`peek_stream_next`]. The bytes are copied.
/// `token` names the document in the page's messages (`Options::notify`).
///
/// # Safety
/// As for [`peek_render_file`]; `token` must be null or a valid C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn peek_stream_new(
    bytes: *const u8,
    len: usize,
    name: *const c_char,
    asset_base: *const c_char,
    image_base: *const c_char,
    remote_images: bool,
    token: *const c_char,
) -> PeekStreamStart {
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller's guarantees, as for `peek_render_file`.
        let (name, bytes, opts) = unsafe { args(bytes, len, name, asset_base, image_base, remote_images) };
        // SAFETY: caller guarantees null or a valid C string.
        let opts = nbhtml::Options { notify: Some(unsafe { opt_string(token) }.unwrap_or_default()), ..opts };
        nbhtml::render_stream(&name, bytes, &opts).map_err(|e| e.to_string())
    }));
    match outcome {
        Ok(Ok(stream)) => PeekStreamStart { stream: Box::into_raw(Box::new(PeekStream(stream))), error: null_mut() },
        Ok(Err(msg)) => PeekStreamStart { stream: null_mut(), error: c_string(msg) },
        Err(_) => PeekStreamStart { stream: null_mut(), error: c_string("internal error while rendering".into()) },
    }
}

/// The next part, in order: HTML and the images it links. At the end,
/// both `html` and `error` are null. Blocks while the part renders
/// (CPU-bound, on all cores). Free the result with [`peek_free_result`].
///
/// # Safety
/// `stream` must come from [`peek_stream_new`] and not be freed. Calls for
/// one stream must not overlap.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn peek_stream_next(stream: *mut PeekStream) -> PeekRenderResult {
    // SAFETY: the caller's guarantees.
    let stream = unsafe { &mut *stream };
    match catch_unwind(AssertUnwindSafe(|| stream.0.next())) {
        Ok(Some(part)) => result(part.html, part.images),
        Ok(None) => PeekRenderResult { html: null_mut(), error: null_mut(), images: null_mut(), image_count: 0 },
        Err(_) => failure("internal error while rendering".into()),
    }
}

/// Free a stream; parts not yet taken are not rendered.
///
/// # Safety
/// `stream` must be null or come from [`peek_stream_new`], and be freed once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn peek_stream_free(stream: *mut PeekStream) {
    if !stream.is_null() {
        // SAFETY: from `Box::into_raw` in `peek_stream_new`.
        drop(unsafe { Box::from_raw(stream) });
    }
}

/// Free a string from this library, such as `PeekStreamStart::error`.
///
/// # Safety
/// `s` must be null or come from this library, and be freed once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn peek_free_string(s: *mut c_char) {
    // SAFETY: the caller's guarantees.
    unsafe { free_string(s) }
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
