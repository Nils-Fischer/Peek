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

/// Exactly one of `html` and `error` is non-null, except at the end of a
/// stream (both NULL). Free with peek_free_result().
typedef struct {
    char *_Nullable html;
    char *_Nullable error;
    PeekImage *_Nullable images;
    size_t image_count;
} PeekRenderResult;

/// Render a file (notebook, Markdown, code or other text) to an HTML document.
/// `name`: the file name; it picks the renderer and is the title.
/// `asset_base`: URL of the web assets folder with trailing slash, or NULL.
/// `image_base`: URL that output images are served under, with trailing
///   slash. Non-NULL: images come back in `images` and the HTML links them.
///   NULL: images are embedded as data: URIs.
/// `remote_images`: let https images load (off for Quick Look).
PeekRenderResult peek_render_file(const uint8_t *_Nullable bytes, size_t len,
                                  const char *_Nullable name,
                                  const char *_Nullable asset_base,
                                  const char *_Nullable image_base,
                                  bool remote_images);

/// Free everything in a result from peek_render_file().
void peek_free_result(PeekRenderResult result);

/// JSON source lines and colours for a thumbnail, or NULL if unavailable.
/// Free the JSON with peek_free_string().
char *_Nullable peek_thumbnail_json(const uint8_t *_Nullable bytes, size_t len,
                                    const char *_Nullable name);

/// A file rendered in parts, so that its start shows before the rest is done.
/// Joined in order, the parts are one HTML document; the first holds the
/// document's head and first screen. It posts "parsed:<token>" and then
/// "shown:<token>" (once painted) to the web view's `peek` message handler.
typedef struct PeekStream PeekStream;

/// Exactly one of `stream` and `error` is non-null. Free `error` with
/// peek_free_string().
typedef struct {
    PeekStream *_Nullable stream;
    char *_Nullable error;
} PeekStreamStart;

/// Start rendering a file in parts; arguments as for peek_render_file().
/// The bytes are copied. Errors (not a notebook, binary) come here.
/// `token` (letters, digits, `-`) names the document in the page's messages
/// "parsed:<token>" and "shown:<token>".
PeekStreamStart peek_stream_new(const uint8_t *_Nullable bytes, size_t len,
                                const char *_Nullable name,
                                const char *_Nullable asset_base,
                                const char *_Nullable image_base,
                                bool remote_images,
                                const char *_Nullable token);

/// The next part and the images it links; both `html` and `error` are NULL
/// at the end. Blocks while the part renders (CPU-bound, on all cores).
/// Not thread-safe: calls for one stream must not overlap.
PeekRenderResult peek_stream_next(PeekStream *_Nonnull stream);

/// Free a stream; parts not yet taken are not rendered.
void peek_stream_free(PeekStream *_Nullable stream);

/// Free a string from this library.
void peek_free_string(char *_Nullable s);
