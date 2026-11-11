#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

/// An output image that the HTML links at `image_base` + `path`.
typedef struct {
    char *_Nonnull path;
    /// Static; not freed.
    const char *_Nonnull mime;
    uint8_t *_Nullable data;
    size_t len;
} PeekImage;

/// Exactly one of `html` and `error` is non-null. Free with peek_free_result().
typedef struct {
    char *_Nullable html;
    char *_Nullable error;
    PeekImage *_Nullable images;
    size_t image_count;
} PeekRenderResult;

/// Render Jupyter notebook JSON to an HTML document.
/// `asset_base`: URL of the web assets folder with trailing slash, or NULL.
/// `image_base`: URL that output images are served under, with trailing
///   slash. Non-NULL: images come back in `images` and the HTML links them.
///   NULL: images are embedded as data: URIs.
/// `remote_images`: let https images load (off for Quick Look).
PeekRenderResult peek_render_notebook(const uint8_t *_Nullable json, size_t len,
                                      const char *_Nullable asset_base,
                                      const char *_Nullable image_base,
                                      const char *_Nullable title,
                                      bool remote_images);

/// Free everything in a result from peek_render_notebook().
void peek_free_result(PeekRenderResult result);
