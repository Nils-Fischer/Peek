//! Render Jupyter notebooks (`.ipynb`) to one self-contained HTML document.
//!
//! Parsing (`ipynb`) follows the model of the `nbv` crate, with output
//! metadata and Markdown attachments added. Rendering:
//! markdown via pulldown-cmark, code via syntect (CSS classes), math is left
//! in `\( \)` / `\[ \]` form for KaTeX auto-render in the host web view.
//!
//! Security: notebooks are untrusted. The document carries a Content Security
//! Policy that only lets scripts with a per-render nonce run, so `<script>` in
//! HTML outputs or markdown does not execute.

mod ansi;
mod highlight;
mod ipynb;
mod markdown;

use base64::Engine;
use rayon::prelude::*;
use ipynb::{Cell, MimeBundle, Notebook, Output, StreamName};
use serde_json::Value;
use std::collections::HashMap;
use std::fmt::Write;

/// Options for [`render_notebook`].
#[derive(Debug, Default, Clone)]
pub struct Options {
    /// URL of the `assets/` folder (KaTeX, `peek.js`), with a trailing slash.
    /// When `None`, no scripts or asset styles are linked (math stays raw TeX).
    pub asset_base: Option<String>,
    /// Document title. Defaults to "Notebook".
    pub title: Option<String>,
    /// Let `https:` images load. Off in Quick Look: a preview makes no
    /// network requests. When off, Markdown images from the web show their
    /// alt text instead.
    pub remote_images: bool,
    /// URL that output images are served under, with a trailing slash. When
    /// set, [`render`] returns them as bytes in [`Rendered::images`] and the
    /// page links them, lazily loaded, instead of embedding base64 `data:`
    /// URIs: WebKit loads image-heavy notebooks about twice as fast.
    pub image_base: Option<String>,
}

/// A rendered notebook and the output images its HTML links.
#[derive(Debug)]
pub struct Rendered {
    pub html: String,
    pub images: Vec<Image>,
}

/// An output image, served at `Options::image_base` + `path`.
#[derive(Debug)]
pub struct Image {
    pub path: String,
    pub mime: &'static str,
    pub data: Vec<u8>,
}

/// What rendering one cell found besides its HTML.
#[derive(Default)]
struct Found {
    cell: usize,
    /// The cell may hold TeX for KaTeX.
    math: bool,
    images: Vec<Image>,
    /// Attachment name → its path in `images`, so each is stored once.
    attachment_paths: HashMap<String, String>,
    /// Bytes of attachment `data:` URIs written so far (without an image base).
    inlined: usize,
}

/// Most attachment data one Markdown cell may embed. Each reference to an
/// attachment repeats its data, so without a limit a small notebook could
/// produce gigabytes of HTML.
const INLINE_LIMIT: usize = 32 << 20;

/// Settings every cell needs.
struct Ctx<'a> {
    lang: &'a str,
    remote_images: bool,
    image_base: Option<&'a str>,
}

#[derive(Debug)]
pub enum Error {
    Parse(serde_json::Error),
    /// Not text. Quick Look then shows its own preview (the file's icon).
    Binary,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Parse(e) => write!(f, "not a valid notebook: {e}"),
            Error::Binary => write!(f, "this is a binary file; Peek shows only text"),
        }
    }
}

impl std::error::Error for Error {}

/// Parse notebook JSON and render it to a full HTML document, with images
/// embedded (`opts.image_base` is ignored).
pub fn render_notebook(json: &str, opts: &Options) -> Result<String, Error> {
    let opts = Options { image_base: None, ..opts.clone() };
    render(json, &opts).map(|r| r.html)
}

/// Like [`render_notebook`], but output images come apart in
/// [`Rendered::images`] when `opts.image_base` is set.
pub fn render(json: &str, opts: &Options) -> Result<Rendered, Error> {
    let nb: Notebook = serde_json::from_str(json).map_err(Error::Parse)?;
    Ok(render_parsed(&nb, opts))
}

/// Largest part of a text file that Peek shows. Highlighting takes about
/// 120–250 ms per MB, depending on the grammar.
const TEXT_LIMIT: usize = 1 << 20;

/// Render any file Peek shows: a notebook, Markdown, or other text (code,
/// data, logs). `name`, the file name, picks the renderer and the grammar,
/// and is the title unless `opts.title` is set.
pub fn render_file(name: &str, bytes: &[u8], opts: &Options) -> Result<Rendered, Error> {
    let opts = &Options { title: opts.title.clone().or_else(|| Some(name.to_string())), ..opts.clone() };
    let ext = name.rsplit_once('.').map_or("", |(_, e)| e).to_ascii_lowercase();
    if ext == "ipynb" {
        return render(&String::from_utf8_lossy(bytes), opts);
    }
    let shown = &bytes[..bytes.len().min(TEXT_LIMIT)];
    let text = decode(shown).ok_or(Error::Binary)?;
    let mut math = false;
    let (layout, mut body) = match ext.as_str() {
        "md" | "markdown" | "mdown" | "mkd" | "mdx" | "rmd" | "qmd" => {
            let (front, text) = match markdown::front_matter(&text) {
                Some((lang, front, rest)) => (highlight::code_block(front, lang), rest),
                None => (String::new(), text.as_str()),
            };
            let html = markdown::to_html(text, &mut math, opts.remote_images, &mut |_| None);
            ("nb", format!(r#"<div class="md">{front}{html}</div>"#))
        }
        _ => ("code", highlight::file_block(&text, name)),
    };
    if shown.len() < bytes.len() {
        let mb = |n: usize| n as f64 / f64::from(1 << 20);
        let _ = write!(body, r#"<p class="note">Showing the first {:.1} MB of {:.1} MB.</p>"#, mb(shown.len()), mb(bytes.len()));
    }
    Ok(Rendered { html: document(&body, opts, math, layout), images: Vec::new() })
}

/// A text file as a highlighted `<pre>`, with no size limit. For the
/// benchmark (`examples/bench.rs`).
pub fn highlight_file(name: &str, text: &str) -> String {
    highlight::file_block(text, name)
}

/// Text from UTF-8 (with or without a byte order mark) or UTF-16 with a
/// byte order mark; other bytes are read as Latin-1. `None`: binary.
/// The end may be cut inside a character: that character is dropped.
fn decode(bytes: &[u8]) -> Option<String> {
    let utf16 = |be: bool| {
        let units = bytes[2..].chunks_exact(2).map(|p| if be { u16::from_be_bytes([p[0], p[1]]) } else { u16::from_le_bytes([p[0], p[1]]) });
        char::decode_utf16(units).map(|c| c.unwrap_or('\u{fffd}')).collect()
    };
    match bytes {
        [0xFF, 0xFE, ..] => return Some(utf16(false)),
        [0xFE, 0xFF, ..] => return Some(utf16(true)),
        _ => {}
    }
    if bytes[..bytes.len().min(8192)].contains(&0) {
        return None;
    }
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    Some(match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(e) if e.error_len().is_none() => String::from_utf8_lossy(&bytes[..e.valid_up_to()]).into_owned(),
        Err(_) => bytes.iter().map(|&b| char::from(b)).collect(),
    })
}

/// Cells render in parallel; nearly all the time goes to highlighting.
fn render_parsed(nb: &Notebook, opts: &Options) -> Rendered {
    let lang = notebook_language(nb);
    let ctx = Ctx { lang: &lang, remote_images: opts.remote_images, image_base: opts.image_base.as_deref() };
    let cells: Vec<(String, Found)> = nb
        .cells
        .par_iter()
        .enumerate()
        .map(|(i, cell)| {
            let (mut html, mut found) = (String::new(), Found { cell: i, ..Found::default() });
            render_cell(&mut html, &mut found, cell, &ctx);
            (html, found)
        })
        .collect();
    let mut body = String::with_capacity(cells.iter().map(|(h, _)| h.len()).sum());
    let (mut math, mut images) = (false, Vec::new());
    for (html, found) in cells {
        body.push_str(&html);
        math |= found.math;
        images.extend(found.images);
    }
    Rendered { html: document(&body, opts, math, "nb"), images }
}

fn notebook_language(nb: &Notebook) -> String {
    let m = &nb.metadata;
    let name = m
        .language_info
        .as_ref()
        .map(|l| l.name.as_str())
        .or_else(|| m.kernelspec.as_ref().and_then(|k| k.language.as_deref()))
        .unwrap_or("python");
    match name {
        "ipython" | "ipython3" => "python".into(),
        other => other.to_lowercase(),
    }
}

fn render_cell(out: &mut String, found: &mut Found, cell: &Cell, ctx: &Ctx) {
    let height = estimate_height(cell);
    let open = |out: &mut String, kind: &str| {
        let _ = write!(out, r#"<div class="cell {kind}" style="contain-intrinsic-size:auto {height}px">"#);
    };
    match cell {
        Cell::Markdown { source, attachments } => {
            open(out, "markdown");
            out.push_str(r#"<div class="prompt"></div><div class="md">"#);
            let mut math = found.math;
            let mut attachment = |name: &str| attachment_url(found, ctx, attachments, name);
            out.push_str(&markdown::to_html(source, &mut math, ctx.remote_images, &mut attachment));
            found.math = math;
            out.push_str("</div></div>\n");
        }
        Cell::Raw { source } => {
            open(out, "raw");
            let _ = write!(out, r#"<div class="prompt"></div><pre class="raw">{}</pre></div>"#, escape(source));
            out.push('\n');
        }
        Cell::Code { source, outputs, execution_count } => {
            let count = prompt_count(*execution_count);
            open(out, "code");
            let _ = write!(
                out,
                r#"<div class="prompt in">[{count}]:</div><div class="input">{}</div>"#,
                highlight::code_block(source, ctx.lang)
            );
            // Like Jupyter, join consecutive chunks of the same stream, so
            // `\r` progress updates collapse to their final state.
            let mut i = 0;
            while i < outputs.len() {
                if let Output::Stream { name, text } = &outputs[i] {
                    let mut joined = text.clone();
                    i += 1;
                    while let Some(Output::Stream { name: next, text }) = outputs.get(i) {
                        if next != name {
                            break;
                        }
                        joined.push_str(text);
                        i += 1;
                    }
                    render_stream(out, name, &joined);
                } else {
                    render_output(out, found, ctx, &outputs[i]);
                    i += 1;
                }
            }
            out.push_str("</div>\n");
        }
        Cell::Unknown => {}
    }
}

fn prompt_count(n: Option<u64>) -> String {
    n.map_or_else(|| "\u{a0}".to_string(), |n| n.to_string())
}

fn render_output(out: &mut String, found: &mut Found, ctx: &Ctx, output: &Output) {
    match output {
        Output::Stream { name, text } => render_stream(out, name, text),
        Output::ExecuteResult { data, metadata, execution_count } => {
            let _ = write!(
                out,
                r#"<div class="prompt out">[{}]:</div><div class="output result">"#,
                prompt_count(*execution_count)
            );
            render_bundle(out, found, ctx, data, metadata);
            out.push_str("</div>");
        }
        Output::DisplayData { data, metadata } => {
            out.push_str(r#"<div class="prompt"></div><div class="output display">"#);
            render_bundle(out, found, ctx, data, metadata);
            out.push_str("</div>");
        }
        Output::Error { ename, evalue, traceback } => {
            let text = if traceback.is_empty() {
                format!("{ename}: {evalue}")
            } else {
                traceback.join("\n")
            };
            let _ = write!(
                out,
                r#"<div class="prompt"></div><div class="output error"><pre>{}</pre></div>"#,
                ansi::to_html(&text)
            );
        }
        Output::Unknown => {}
    }
}

fn render_stream(out: &mut String, name: &StreamName, text: &str) {
    let class = match name {
        StreamName::Stdout | StreamName::Other => "stdout",
        StreamName::Stderr => "stderr",
    };
    let _ = write!(
        out,
        r#"<div class="prompt"></div><div class="output stream {class}"><pre>{}</pre></div>"#,
        ansi::to_html(text)
    );
}

/// MIME types whose output needs JavaScript to show (widgets, interactive
/// charts). Scripts do not run here.
const NEEDS_JS: &[&str] = &[
    "application/vnd.jupyter.widget-view",
    "application/vnd.plotly",
    "application/vnd.vegalite",
    "application/vnd.vega.",
    "application/vnd.bokehjs",
    "application/vnd.holoviews",
    "application/javascript",
];

/// Pick the richest MIME type we can show, in Jupyter's priority order
/// (minus `application/javascript`, which never runs here).
fn render_bundle(out: &mut String, found: &mut Found, ctx: &Ctx, data: &MimeBundle, meta: &HashMap<String, Value>) {
    if data.mimes().any(|k| NEEDS_JS.iter().any(|p| k.starts_with(p))) {
        render_needs_js(out, found, ctx, data, meta);
    } else if let Some(html) = data.text("text/html") {
        found.math |= may_have_tex(&html);
        // Custom-styled HTML usually assumes a white page; show it on a light
        // card. pandas tables follow the page theme.
        let class = if html.contains("<style") && !html.contains(r#"class="dataframe""#) {
            "html light-card"
        } else {
            "html"
        };
        let _ = write!(out, r#"<div class="{class}">{html}</div>"#);
    } else if let Some(md) = data.text("text/markdown") {
        let html = markdown::to_html(&md, &mut found.math, ctx.remote_images, &mut |_| None);
        let _ = write!(out, r#"<div class="md">{html}</div>"#);
    } else if let Some(tex) = data.text("text/latex") {
        found.math = true;
        let _ = write!(out, r#"<div class="latex">{}</div>"#, escape(&latex_as_display(&tex)));
    } else if render_image(out, found, ctx, data, meta) {
    } else if let Some(text) = data.text("text/plain") {
        let _ = write!(out, "<pre>{}</pre>", ansi::to_html(&text));
    }
}

/// The richest image in `data`, if any, at the size in `meta` (IPython's
/// retina figures store pixels at twice their displayed size). With
/// `ctx.image_base`, a raster image is decoded into `found.images` and
/// linked; otherwise it is embedded as a `data:` URI.
fn render_image(out: &mut String, found: &mut Found, ctx: &Ctx, data: &MimeBundle, meta: &HashMap<String, Value>) -> bool {
    let Some((mime, src)) = image_data_uri(data) else { return false };
    let mut size = ipynb::image_size(meta, mime);
    let linked = ctx.image_base.filter(|_| mime != "image/svg+xml").and_then(|base| {
        let bytes = data_uri_bytes(&src)?;
        if size == (None, None) {
            size = png_size(&bytes).map_or((None, None), |(w, h)| (Some(w), Some(h)));
        }
        Some(format!("{base}{}", store_image(found, mime, bytes, "")))
    });
    let mut size_attrs = String::new();
    if let Some(w) = size.0 {
        let _ = write!(size_attrs, r#" width="{w}""#);
    }
    if let Some(h) = size.1 {
        let _ = write!(size_attrs, r#" height="{h}""#);
    }
    let size = size_attrs;
    match linked {
        Some(url) => {
            let _ = write!(out, r#"<img alt="" src="{}" loading="lazy" decoding="async"{size}>"#, escape(&url));
        }
        None => {
            let _ = write!(out, r#"<img alt="" src="{}"{size}>"#, escape(&src));
        }
    }
    true
}

/// Pixel size from a PNG header, so the page keeps its layout while the
/// image loads. Clamped like metadata sizes.
fn png_size(png: &[u8]) -> Option<(u32, u32)> {
    if png.get(..8)? != b"\x89PNG\r\n\x1a\n" || png.get(12..16)? != b"IHDR" {
        return None;
    }
    let side = |at: usize| {
        let b = png.get(at..at + 4)?;
        let v = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        (v >= 1).then(|| v.min(ipynb::MAX_SIDE as u32))
    };
    Some((side(16)?, side(20)?))
}

/// Keep `bytes` in `found.images`; returns its path under the image base.
fn store_image(found: &mut Found, mime: &'static str, bytes: Vec<u8>, kind: &str) -> String {
    let ext = match mime {
        "image/jpeg" => "jpg",
        "image/svg+xml" => "svg",
        other => other.trim_start_matches("image/"),
    };
    let path = format!("{}-{kind}{}.{ext}", found.cell, found.images.len());
    found.images.push(Image { path: path.clone(), mime, data: bytes });
    path
}

fn data_uri_bytes(uri: &str) -> Option<Vec<u8>> {
    let (head, payload) = uri.split_once(',')?;
    if head.ends_with(";base64") {
        base64::engine::general_purpose::STANDARD.decode(payload).ok()
    } else {
        None
    }
}

/// URL for `attachment:<name>` in a Markdown cell. With an image base, each
/// attachment is stored once and linked; otherwise it is embedded, up to
/// `INLINE_LIMIT` bytes per cell.
fn attachment_url(found: &mut Found, ctx: &Ctx, attachments: &HashMap<String, MimeBundle>, name: &str) -> Option<String> {
    if let (Some(base), Some(path)) = (ctx.image_base, found.attachment_paths.get(name)) {
        return Some(format!("{base}{path}"));
    }
    let (mime, uri) = image_data_uri(attachments.get(name)?)?;
    if let Some(base) = ctx.image_base {
        let path = store_image(found, mime, data_uri_bytes(&uri)?, "a");
        found.attachment_paths.insert(name.to_string(), path.clone());
        return Some(format!("{base}{path}"));
    }
    found.inlined = found.inlined.saturating_add(uri.len());
    (found.inlined <= INLINE_LIMIT).then_some(uri)
}

/// The richest image in `data` as a `data:` URI. SVG becomes base64 too:
/// it is shown with `<img>`, so scripts inside it cannot run.
pub(crate) fn image_data_uri(data: &MimeBundle) -> Option<(&'static str, String)> {
    if let Some(svg) = data.text("image/svg+xml") {
        let b64 = base64::engine::general_purpose::STANDARD.encode(svg.as_bytes());
        return Some(("image/svg+xml", format!("data:image/svg+xml;base64,{b64}")));
    }
    ["image/png", "image/jpeg", "image/gif", "image/webp"].into_iter().find_map(|mime| {
        let b64: String = data.text(mime)?.chars().filter(|c| !c.is_ascii_whitespace()).collect();
        // Untrusted: only base64 may go into the attribute.
        let valid = b64.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='));
        valid.then(|| (mime, format!("data:{mime};base64,{b64}")))
    })
}

/// A widget or interactive chart. Show a static image if the notebook saved
/// one, else readable text (such as a tqdm progress line), else a note.
fn render_needs_js(out: &mut String, found: &mut Found, ctx: &Ctx, data: &MimeBundle, meta: &HashMap<String, Value>) {
    if render_image(out, found, ctx, data, meta) {
        return;
    }
    // A repr such as `HBox(children=(…))` or `alt.Chart(…)` is not useful.
    let text = data.text("text/plain").filter(|t| {
        let head = t.trim_start();
        let name_end = head.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.'));
        !matches!(name_end.map(|i| &head[i..i + 1]), Some("(")) && !head.starts_with('<')
    });
    match text {
        Some(text) => {
            let _ = write!(out, "<pre>{}</pre>", ansi::to_html(&text));
        }
        None => out.push_str(r#"<div class="needs-js">Interactive output: open the notebook in Jupyter to see it.</div>"#),
    }
}


/// Rough height in px of a cell. With `content-visibility: auto`, WebKit
/// skips layout of off-screen cells and uses this size instead, so the
/// scroll bar is about right before the user gets there.
fn estimate_height(cell: &Cell) -> usize {
    const CODE_LINE: usize = 18; // 12.5px × 1.45
    const TEXT_LINE: usize = 22; // 14px × 1.55
    let lines = |s: &str| s.lines().count().max(1);
    match cell {
        Cell::Markdown { source, .. } => lines(source) * TEXT_LINE,
        Cell::Raw { source } => lines(source) * CODE_LINE + 20,
        Cell::Code { source, outputs, .. } => {
            let outputs: usize = outputs
                .iter()
                .map(|o| match o {
                    Output::Stream { text, .. } => lines(text) * CODE_LINE,
                    Output::Error { traceback, .. } => traceback.iter().map(|t| lines(t)).sum::<usize>() * CODE_LINE,
                    Output::ExecuteResult { data, metadata, .. } | Output::DisplayData { data, metadata } => {
                        if let Some(mime) = data.mimes().find(|m| m.starts_with("image/")) {
                            ipynb::image_size(metadata, mime).1.map_or(320, |h| h as usize)
                        } else if let Some(html) = data.text("text/html") {
                            html.matches("<tr").count().max(1) * 26 + 20
                        } else {
                            data.text("text/plain").as_deref().map_or(0, lines) * CODE_LINE
                        }
                    }
                    Output::Unknown => 0,
                })
                .sum();
            lines(source) * CODE_LINE + 20 + outputs
        }
        Cell::Unknown => 0,
    }
}

/// Whether HTML may hold TeX that peek.js typesets: its delimiters `$$`,
/// `\(`, `\[` and `\begin{…}`. Conservative: a backslash or dollar written
/// as an HTML entity counts too, since the browser decodes it.
pub(crate) fn may_have_tex(html: &str) -> bool {
    const SIGNS: [&str; 6] = ["$$", "\\(", "\\[", "\\begin{", "&bsol;", "&dollar;"];
    SIGNS.iter().any(|s| html.contains(s)) || has_char_reference(html, &['\\', '$'])
}

/// Whether `html` holds a numeric character reference (`&#92;`, `&#x5C;`,
/// `&#092;`, …) for one of `chars`.
fn has_char_reference(html: &str, chars: &[char]) -> bool {
    html.match_indices("&#").any(|(at, _)| {
        let rest = &html[at + 2..];
        let (radix, digits) = match rest.strip_prefix(['x', 'X']) {
            Some(hex) => (16, hex),
            None => (10, rest),
        };
        let end = digits.find(|c: char| !c.is_digit(radix)).unwrap_or(digits.len());
        u32::from_str_radix(&digits[..end], radix)
            .ok()
            .and_then(char::from_u32)
            .is_some_and(|c| chars.contains(&c))
    })
}

/// `$$x$$` / `$x$` → `\[x\]`. Other forms (`\begin{…}`) pass through for
/// KaTeX's environment delimiters.
fn latex_as_display(tex: &str) -> String {
    let t = tex.trim();
    let inner = t
        .strip_prefix("$$")
        .and_then(|s| s.strip_suffix("$$"))
        .or_else(|| t.strip_prefix('$').and_then(|s| s.strip_suffix('$')));
    match inner {
        Some(inner) => format!("\\[{inner}\\]"),
        None => t.to_string(),
    }
}

/// KaTeX loads only when `math` is set: it is the only script. `layout` is
/// the class of `<main>`: `nb` (a column of cells or Markdown) or `code`
/// (a whole file, without a frame).
fn document(body: &str, opts: &Options, math: bool, layout: &str) -> String {
    let nonce = nonce();
    let title = escape(opts.title.as_deref().unwrap_or("Notebook"));
    let mut head = String::new();
    // Hosts serve assets from a custom scheme (peek://); allow it by name.
    let assets = opts.asset_base.as_deref().map(escape).unwrap_or_default();
    let remote = if opts.remote_images { " https:" } else { "" };
    if let (Some(base), true) = (&opts.asset_base, math) {
        let base = escape(base);
        let _ = write!(
            head,
            r#"<link rel="stylesheet" href="{base}katex/katex.min.css">
<script defer nonce="{nonce}" src="{base}katex/katex.min.js"></script>
<script defer nonce="{nonce}" src="{base}katex/contrib/auto-render.min.js"></script>
<script defer nonce="{nonce}" src="{base}peek.js"></script>"#
        );
    }
    format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; base-uri 'none'; form-action 'none'; script-src 'nonce-{nonce}'; style-src 'unsafe-inline' 'self' file: {assets}; font-src 'self' file: data: {assets}; img-src 'self' file: data: {assets}{remote}">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="light dark">
<title>{title}</title>
{head}
<style>{BASE_CSS}</style>
</head><body><main class="{layout}">
{body}</main></body></html>
"#
    )
}

/// Unpredictable per render. Not for cryptography; it only has to be
/// unknown to the notebook author when the notebook was written.
fn nonce() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default(),
    );
    format!("{:016x}", h.finish())
}

pub(crate) fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    escape_into(&mut out, s);
    out
}

pub(crate) fn escape_into(out: &mut String, s: &str) {
    let mut rest = s;
    while let Some(i) = rest.find(['&', '<', '>', '"', '\'']) {
        out.push_str(&rest[..i]);
        out.push_str(match rest.as_bytes()[i] {
            b'&' => "&amp;",
            b'<' => "&lt;",
            b'>' => "&gt;",
            b'"' => "&quot;",
            _ => "&#39;",
        });
        rest = &rest[i + 1..];
    }
    out.push_str(rest);
}

const BASE_CSS: &str = include_str!("notebook.css");
