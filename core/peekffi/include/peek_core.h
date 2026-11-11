#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

/// Exactly one field is non-null. Free both with peek_free_string().
typedef struct {
    char *_Nullable html;
    char *_Nullable error;
} PeekRenderResult;

/// Render Jupyter notebook JSON to a self-contained HTML document.
/// `asset_base`: URL of the web assets folder with trailing slash, or NULL.
/// `remote_images`: let https images load (off for Quick Look).
PeekRenderResult peek_render_notebook(const uint8_t *_Nullable json, size_t len,
                                      const char *_Nullable asset_base,
                                      const char *_Nullable title,
                                      bool remote_images);

/// Free a string returned by this library. NULL is a no-op.
void peek_free_string(char *_Nullable s);
