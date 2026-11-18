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
mod json;
mod markdown;
mod table;
mod thumbnail;

use base64::Engine;
use rayon::prelude::*;
use highlight::Kind;
use ipynb::{Cell, MimeBundle, Notebook, Output, StreamName};
use serde_json::Value;
use std::collections::HashMap;
use std::fmt::Write;

pub use thumbnail::thumbnail_json;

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
    /// Token of this document for the web view's `peek` message handler.
    /// When set, the page posts `parsed:<token>` once the first part of a
    /// [`Stream`] is in, and `shown:<token>` once it is painted (Peek's web
    /// view waits for it); with math in the first part, `peek.js` posts them
    /// after KaTeX. The token tells a document's messages from those of the
    /// one before. Only ASCII letters, digits and `-` are kept.
    pub notify: Option<String>,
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
    let nb = Notebook::parse(json).map_err(Error::Parse)?;
    let title = opts.title.as_deref().unwrap_or("Notebook");
    Ok(Stream::new(cells(nb, opts), "nb", title, opts).into_rendered())
}

/// Like [`render_stream`], but all parts at once.
pub fn render_file(name: &str, bytes: &[u8], opts: &Options) -> Result<Rendered, Error> {
    render_stream(name, bytes, opts).map(Stream::into_rendered)
}

/// Largest part of a text file that Peek shows: a safety limit for memory.
/// The text is held whole while its parts render; WebKit needs about 3 MB
/// per MB of plain text (see `highlight::COLOURS` for colours).
const TEXT_LIMIT: usize = 128 << 20;

/// Largest Markdown file that is rendered as a document. Its rendering
/// does not come in parts, so a larger file shows as highlighted Markdown
/// source, which does.
const MARKDOWN_LIMIT: usize = 4 << 20;

/// Render any file Peek shows, in parts: a notebook, Markdown, or other
/// text (code, data, logs). `name`, the file name, picks the renderer and
/// the grammar, and is the title unless `opts.title` is set. Errors (not a
/// notebook, binary) come here; the parts cannot fail.
pub fn render_stream(name: &str, bytes: &[u8], opts: &Options) -> Result<Stream, Error> {
    let title = opts.title.as_deref().unwrap_or(name);
    let ext = name.rsplit_once('.').map_or("", |(_, e)| e).to_ascii_lowercase();
    if ext == "ts" && is_mpeg_ts(bytes) {
        return Err(Error::Binary);
    }
    if ext == "ipynb" {
        let nb = Notebook::parse(&String::from_utf8_lossy(bytes)).map_err(Error::Parse)?;
        return Ok(Stream::new(cells(nb, opts), "nb", title, opts));
    }
    let delimiter = match ext.as_str() {
        "tsv" => Some(b'\t'),
        "csv" => Some(b','),
        _ => None,
    };
    let limit = if delimiter.is_some() { table::INPUT_LIMIT } else { TEXT_LIMIT };
    let shown = &bytes[..bytes.len().min(limit)];
    let text = decode(shown).ok_or(Error::Binary)?;
    if let Some(delimiter) = delimiter {
        let table = table::Stream::new(text, delimiter, shown.len() < bytes.len());
        return Ok(Stream::new(Body::Table(table), "table", title, opts));
    }
    let markdown = matches!(ext.as_str(), "md" | "markdown" | "mdown" | "mkd" | "mdx" | "rmd" | "qmd");
    if markdown && text.len() <= MARKDOWN_LIMIT {
        let (front, rest) = match markdown::front_matter(&text) {
            Some((lang, front, rest)) => (highlight::code_block(front, lang), rest),
            None => (String::new(), text.as_str()),
        };
        let mut math = false;
        let chunks = matches!(ext.as_str(), "rmd" | "qmd");
        let html = markdown::to_html(rest, &mut math, opts.remote_images, &mut |_| None, chunks);
        let body = Body::Whole(Some((format!(r#"<div class="md">{front}{html}</div>"#), math)));
        return Ok(Stream::new(body, "nb", title, opts));
    }
    // Old Mac text ends its lines with CR only; WebKit shows them as lines,
    // so the parsers and the line numbers must see them too.
    // (Not in ANSI logs: there a `\r` writes over the line.)
    let cr_only = !text.contains('\n') && text.contains('\r') && !text.contains("\x1b[");
    let text = if cr_only { text.replace('\r', "\n") } else { text };
    if text.len() <= MARKDOWN_LIMIT
        && let Some(nb) = ipynb::percent_script(&ext, &text)
    {
        return Ok(Stream::new(cells(nb, opts), "nb", title, opts));
    }
    let text = if matches!(ext.as_str(), "json" | "geojson" | "jsonc" | "json5")
        && text.split_inclusive('\n').any(|line| line.len() > highlight::LONG_LINE)
    {
        json::indent(&text).unwrap_or(text)
    } else {
        text
    };
    // The gutter is as wide as the last line number it shows.
    let lines = text.bytes().filter(|&b| b == b'\n').count() + 1;
    let digits = lines.min(GUTTER_LINES).to_string().len().max(2);
    let mut stream = Stream::new(Body::Text(highlight::file_stream(text, name)), "code", title, opts);
    if let Some(head) = &mut stream.head
        && head.ends_with(r#"<pre class="hl">"#)
    {
        head.truncate(head.len() - 1);
        let _ = write!(head, r#" style="--gutter:{digits}ch">"#);
    }
    if shown.len() < bytes.len() {
        let mb = |n: usize| n as f64 / f64::from(1 << 20);
        stream.note = Some(format!("Showing the first {:.0} MB of {:.0} MB.", mb(shown.len()), mb(bytes.len())));
    }
    Ok(stream)
}

/// A document in parts, in order, so that the start of a large file shows
/// before the rest is done. The first part holds the document's head and
/// its first screen; joined, the parts are the whole document. Each
/// [`Iterator::next`] call does the work for its part (CPU-bound, parallel).
pub struct Stream {
    body: Body,
    /// The start of the document; sent with the first part.
    head: Option<String>,
    nonce: String,
    layout: &'static str,
    asset_base: Option<String>,
    early_script: bool,
    /// `Options::notify`, cleaned.
    notify: Option<String>,
    math: bool,
    ended: bool,
    line: usize,
    /// Shown at the end of a text file: it was cut at `TEXT_LIMIT`.
    note: Option<String>,
}

/// One part of a [`Stream`]: HTML, and the output images it links.
#[derive(Debug)]
pub struct Part {
    pub html: String,
    pub images: Vec<Image>,
}

enum Body {
    /// A text file, highlighted in blocks; one part each.
    Text(highlight::Stream),
    /// Rows in a CSV or TSV file.
    Table(table::Stream),
    /// Notebook cells, rendered in waves; one part each.
    Cells(Cells),
    /// One part, and whether it may hold TeX.
    Whole(Option<(String, bool)>),
}

/// Ends the first part (`Options::notify`). Posts "parsed" at once, and
/// "shown" after the next rendering update, once the first screen is
/// painted: the parser adds parts to the page without laying it out.
/// `token` holds only letters, digits and `-`.
fn shown_js(token: &str) -> String {
    format!(
        "(m => {{ m?.postMessage(\"parsed:{token}\"); \
         requestAnimationFrame(() => setTimeout(() => m?.postMessage(\"shown:{token}\"))) \
         }})(window.webkit?.messageHandlers?.peek)"
    )
}

/// The first part of a text file takes more blocks until it has this many
/// rows (a screen is 48 rows at Quick Look's 1000 px) or `FIRST_HTML`
/// bytes. A full first block (16 KB of text) passes the byte budget, so the
/// first part does not wait for a wave; one cut short by a long line takes
/// that line's blocks, which cost little.
const FIRST_ROWS: usize = 60;
const FIRST_HTML: usize = 16 << 10;
/// Lines that get a number. Each number is text in the page, so a file of
/// many short lines (such as a log of blank lines) would grow without end;
/// after this many lines, the gutter stays empty.
const GUTTER_LINES: usize = 1_000_000;
/// Height of a row of code in a file, in px (`main.code pre.hl`: 13px × 1.6).
const ROW_PX: f64 = 20.8;

impl Stream {
    fn new(body: Body, layout: &'static str, title: &str, opts: &Options) -> Stream {
        let nonce = nonce();
        let asset_base = opts.asset_base.clone();
        let notify: Option<String> = opts.notify.as_ref().map(|t| t.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect());
        let early_script = layout == "nb" && !opts.remote_images && asset_base.is_some();
        let head = head(title, opts, &nonce, layout, early_script.then(|| notify.as_deref().unwrap_or_default()));
        Stream { body, head: Some(head), nonce, layout, asset_base, early_script, notify, math: false, ended: false, line: 1, note: None }
    }

    /// All parts as one document.
    pub fn into_rendered(self) -> Rendered {
        let mut rendered = Rendered { html: String::new(), images: Vec::new() };
        for part in self {
            rendered.html.push_str(&part.html);
            rendered.images.extend(part.images);
        }
        rendered
    }

    /// The end of the document: KaTeX when a part may hold math. It loads
    /// last, so it typesets once all parts are in.
    fn tail(&self) -> String {
        let mut tail = String::new();
        if self.layout == "table" {
            tail.push_str("</tbody></table>");
        }
        if let Some(note) = &self.note {
            let _ = write!(tail, r#"<span class="part note">{}</span>"#, escape(note));
        }
        tail.push_str(if self.layout == "code" { "</pre></main>" } else { "</main>" });
        if let (Some(base), true) = (&self.asset_base, self.math) {
            let (base, nonce) = (escape(base), &self.nonce);
            let _ = write!(
                tail,
                r#"
<link rel="stylesheet" href="{base}katex/katex.min.css">
<script defer nonce="{nonce}" src="{base}katex/katex.min.js"></script>
<script defer nonce="{nonce}" src="{base}katex/contrib/auto-render.min.js"></script>"#,
            );
            if !self.early_script {
                let token = self.notify.as_deref().unwrap_or_default();
                let _ = write!(tail, r#"<script defer nonce="{nonce}" src="{base}peek.js" data-token="{token}"></script>"#);
            }
        }
        tail.push_str("</body></html>\n");
        tail
    }
}

impl Iterator for Stream {
    type Item = Part;

    fn next(&mut self) -> Option<Part> {
        if self.ended {
            return None;
        }
        let first = self.head.is_some();
        let mut html = self.head.take().unwrap_or_default();
        let (mut images, mut math) = (Vec::new(), false);
        let more = match &mut self.body {
            Body::Text(text) => {
                let (mut rows, mut bytes) = (0, 0);
                while let Some(block) = text.next() {
                    // Off-screen parts skip layout; the height is exact
                    // for code, an estimate for wrapped text.
                    let class = match block.kind {
                        Kind::Code => "part",
                        Kind::Long => "part long",
                        Kind::Note => "part note",
                    };
                    let height = (block.rows as f64 * ROW_PX).ceil();
                    let _ = write!(
                        html,
                        r#"<span class="{class}" style="contain-intrinsic-size:auto 0px auto {height}px""#,
                    );
                    if block.lines > 0 && self.line <= GUTTER_LINES {
                        html.push_str(r#" data-lines=""#);
                        let _ = write!(html, "{}", self.line);
                        for n in self.line + 1..self.line + block.lines {
                            let _ = write!(html, "\n{n}");
                        }
                        self.line += block.lines;
                        html.push('"');
                    }
                    html.push('>');
                    html.push_str(&block.html);
                    html.push_str("</span>");
                    rows += block.rows;
                    bytes += block.html.len();
                    if !first || rows >= FIRST_ROWS || bytes >= FIRST_HTML {
                        break;
                    }
                }
                rows > 0
            }
            Body::Cells(cells) => cells.next(&mut html, &mut math, &mut images),
            Body::Table(table) => {
                let more = table.next(&mut html);
                if !more {
                    self.note = table.note();
                }
                more
            }
            Body::Whole(whole) => match whole.take() {
                Some((body, m)) => {
                    html.push_str(&body);
                    math = m;
                    true
                }
                None => false,
            },
        };
        self.math |= math;
        if let (true, Some(token), false) = (first, &self.notify, math) {
            let _ = write!(html, r#"<script nonce="{}">{}</script>"#, self.nonce, shown_js(token));
        }
        if !more {
            self.ended = true;
            // The text or notebook is no longer needed; the host may keep
            // the stream as long as the page shows.
            self.body = Body::Whole(None);
            html.push_str(&self.tail());
        }
        Some(Part { html, images })
    }
}

/// Notebook cells, rendered in waves. The cells of a wave render in
/// parallel; nearly all the time goes to highlighting.
struct Cells {
    nb: Notebook,
    lang: String,
    next: usize,
    remote_images: bool,
    image_base: Option<String>,
}

/// Estimated height of the first wave of cells, in px: a screen and more.
const FIRST_PX: usize = 2000;
/// Estimated height of a later wave.
const WAVE_PX: usize = 40_000;

fn cells(nb: Notebook, opts: &Options) -> Body {
    let lang = notebook_language(&nb);
    let (remote_images, image_base) = (opts.remote_images, opts.image_base.clone());
    Body::Cells(Cells { nb, lang, next: 0, remote_images, image_base })
}

impl Cells {
    /// Render the next wave into `out`. False when no cells are left.
    fn next(&mut self, out: &mut String, math: &mut bool, images: &mut Vec<Image>) -> bool {
        let cells = &self.nb.cells;
        let (start, mut end, mut height) = (self.next, self.next, 0);
        let budget = if start == 0 { FIRST_PX } else { WAVE_PX };
        while end < cells.len() && (end == start || height < budget) {
            height += estimate_height(&cells[end]);
            end += 1;
        }
        self.next = end;
        let ctx = Ctx { lang: &self.lang, remote_images: self.remote_images, image_base: self.image_base.as_deref() };
        let rendered: Vec<(String, Found)> = cells[start..end]
            .par_iter()
            .enumerate()
            .map(|(i, cell)| {
                let (mut html, mut found) = (String::new(), Found { cell: start + i, ..Found::default() });
                render_cell(&mut html, &mut found, cell, &ctx);
                (html, found)
            })
            .collect();
        // Rendered cells are not needed again; drop their sources and outputs.
        self.nb.cells[start..end].fill_with(|| Cell::Unknown);
        out.reserve(rendered.iter().map(|(h, _)| h.len()).sum());
        for (html, found) in rendered {
            out.push_str(&html);
            *math |= found.math;
            images.extend(found.images);
        }
        end > start
    }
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

/// Whether a `.ts` file is an MPEG transport stream (video), not
/// TypeScript. Video has a sync byte (0x47) every 188 bytes from some start
/// in the first packet, and bytes that are not UTF-8 text. Both must hold:
/// TypeScript can have `G` at those places, and a recording may start in
/// the middle of a packet.
pub(crate) fn is_mpeg_ts(bytes: &[u8]) -> bool {
    const PACKET: usize = 188;
    let head = &bytes[..bytes.len().min(8 * PACKET)];
    // Text with a byte order mark (UTF-8 or UTF-16) is never video.
    if [&b"\xEF\xBB\xBF"[..], b"\xFF\xFE", b"\xFE\xFF"].iter().any(|bom| head.starts_with(bom)) {
        return false;
    }
    let text = match std::str::from_utf8(head) {
        Ok(_) => !head.contains(&0),
        Err(e) => e.error_len().is_none() && !head[..e.valid_up_to()].contains(&0),
    };
    // At least three packets, so that a short Latin-1 text with a `G` or
    // two at those places stays text.
    let synced = (0..PACKET.min(head.len())).any(|start| {
        let marks: Vec<_> = (start..head.len()).step_by(PACKET).collect();
        marks.len() >= 3 && marks.iter().all(|&at| head[at] == 0x47)
    });
    !text && synced
}

fn notebook_language(nb: &Notebook) -> String {
    metadata_language(&nb.metadata)
}

fn metadata_language(m: &ipynb::NotebookMetadata) -> String {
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
            out.push_str(&markdown::to_html(source, &mut math, ctx.remote_images, &mut attachment, false));
            found.math = math;
            out.push_str("</div></div>\n");
        }
        Cell::Raw { source } => {
            open(out, "raw");
            let _ = write!(out, r#"<div class="prompt"></div><pre class="raw">{}</pre></div>"#, escape(source));
            out.push('\n');
        }
        Cell::Code { source, outputs, execution_count } => {
            open(out, "code");
            code_input(out, source, ctx.lang, *execution_count);
            // Like Jupyter, join consecutive chunks of the same stream, so
            // `\r` progress updates collapse to their final state.
            let mut i = 0;
            while i < outputs.len() {
                if let Output::Stream { name, text } = &outputs[i] {
                    let mut joined = StreamOutput::default();
                    joined.push(text);
                    i += 1;
                    while let Some(Output::Stream { name: next, text }) = outputs.get(i) {
                        if next != name {
                            break;
                        }
                        joined.push(text);
                        i += 1;
                    }
                    render_stream_output(out, name, &joined);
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

fn code_input(out: &mut String, source: &str, lang: &str, count: Option<u64>) {
    let _ = write!(
        out,
        r#"<div class="prompt in">[{}]:</div><div class="input">{}</div>"#,
        prompt_count(count),
        highlight::code_block(source, lang)
    );
}

fn render_output(out: &mut String, found: &mut Found, ctx: &Ctx, output: &Output) {
    match output {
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
        Output::Stream { .. } | Output::Unknown => {}
    }
}

const OUTPUT_LINES: usize = 1_000;
const OUTPUT_BYTES: usize = 128 << 10;

#[derive(Default)]
struct StreamOutput {
    text: String,
    lines: usize,
    cut: bool,
}

impl StreamOutput {
    fn push(&mut self, chunk: &str) {
        if self.cut || chunk.is_empty() {
            return;
        }
        let mut end = if self.lines == OUTPUT_LINES {
            0
        } else {
            chunk.floor_char_boundary(OUTPUT_BYTES - self.text.len())
        };
        for (at, byte) in chunk.bytes().take(end).enumerate() {
            if byte == b'\n' {
                self.lines += 1;
                if self.lines == OUTPUT_LINES {
                    end = at + 1;
                    break;
                }
            }
        }
        self.text.push_str(&chunk[..end]);
        self.cut = end < chunk.len();
    }
}

fn render_stream_output(out: &mut String, name: &StreamName, stream: &StreamOutput) {
    let class = match name {
        StreamName::Stdout | StreamName::Other => "stdout",
        StreamName::Stderr => "stderr",
    };
    let _ = write!(
        out,
        r#"<div class="prompt"></div><div class="output stream {class}"><pre>{}</pre>"#,
        ansi::to_html(&stream.text)
    );
    if stream.cut {
        out.push_str(r#"<div class="output-note">Some stream output was cut.</div>"#);
    }
    out.push_str("</div>");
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
        let html = markdown::to_html(&md, &mut found.math, ctx.remote_images, &mut |_| None, false);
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
    let base = ctx.image_base.filter(|_| mime != "image/svg+xml");
    let bytes = if base.is_some() || (mime == "image/jpeg" && size == (None, None)) {
        data_uri_bytes(&src)
    } else {
        None
    };
    if size == (None, None) && let Some(bytes) = &bytes {
        let dimensions = match mime {
            "image/png" => png_size(bytes),
            "image/jpeg" => jpeg_size(bytes),
            _ => None,
        };
        if let Some((width, height)) = dimensions {
            size = (Some(width), Some(height));
        }
    }
    let linked = base.zip(bytes).map(|(base, bytes)| format!("{base}{}", store_image(found, mime, bytes, "")));
    let mut size_attrs = String::new();
    if let Some(w) = size.0 {
        let _ = write!(size_attrs, r#" width="{w}""#);
    }
    if let Some(h) = size.1 {
        let _ = write!(size_attrs, r#" height="{h}""#);
    }
    let size = size_attrs;
    let alt = escape(&data.image_alt());
    match linked {
        Some(url) => {
            let _ = write!(out, r#"<img alt="{alt}" src="{}" loading="lazy" decoding="async"{size}>"#, escape(&url));
        }
        None => {
            let _ = write!(out, r#"<img alt="{alt}" src="{}"{size}>"#, escape(&src));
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

/// Pixel size from the baseline or progressive JPEG frame header.
fn jpeg_size(jpeg: &[u8]) -> Option<(u32, u32)> {
    let mut rest = jpeg.strip_prefix(b"\xff\xd8")?;
    while let Some(markers) = rest.strip_prefix(b"\xff") {
        let at = markers.iter().position(|&byte| byte != 0xff)?;
        let (&marker, payload) = markers[at..].split_first()?;
        match marker {
            0xd9 | 0xda => return None,
            0x01 | 0xd0..=0xd7 => {
                rest = payload;
                continue;
            }
            _ => {}
        }
        let length = u16::from_be_bytes(payload.get(..2)?.try_into().ok()?) as usize;
        if length < 2 {
            return None;
        }
        let segment = payload.get(..length)?;
        if matches!(marker, 0xc0 | 0xc2) && length >= 8 {
            let side = |at| {
                let value = u16::from_be_bytes(segment.get(at..at + 2)?.try_into().ok()?) as u32;
                (value > 0).then(|| value.min(ipynb::MAX_SIDE as u32))
            };
            return Some((side(5)?, side(3)?));
        }
        rest = &payload[length..];
    }
    None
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
        !name_end.is_some_and(|i| head[i..].starts_with('(')) && !head.starts_with('<')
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
            // Next chunks of one stream merge into one text, which is cut
            // like `StreamOutput` does: count the lines of each merged run.
            let mut streams = 0;
            let mut i = 0;
            while i < outputs.len() {
                let Output::Stream { name, .. } = &outputs[i] else {
                    i += 1;
                    continue;
                };
                let (mut breaks, mut bytes, mut open) = (0usize, 0usize, false);
                while let Some(Output::Stream { name: next, text }) = outputs.get(i) {
                    if next != name {
                        break;
                    }
                    if bytes < OUTPUT_BYTES {
                        let shown = &text[..text.floor_char_boundary(OUTPUT_BYTES - bytes)];
                        breaks += shown.bytes().filter(|&b| b == b'\n').count();
                        bytes += shown.len();
                        if !shown.is_empty() {
                            open = !shown.ends_with('\n');
                        }
                    }
                    i += 1;
                }
                streams += (breaks + usize::from(open)).clamp(1, OUTPUT_LINES) * CODE_LINE;
            }
            let outputs: usize = streams + outputs
                .iter()
                .map(|o| match o {
                    Output::Stream { .. } => 0,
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
                .sum::<usize>();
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

/// The start of a document, up to its first part. `layout` is the class of
/// `<main>`: `nb` (a column of cells or Markdown) or `code` (a whole file,
/// without a frame). Load the image error handler before the first image.
/// KaTeX comes in the tail, when the renderer knows if the page has math.
fn head(title: &str, opts: &Options, nonce: &str, layout: &str, image_fallback: Option<&str>) -> String {
    let title = escape(title);
    // Hosts serve assets from a custom scheme (peek://); allow it by name.
    let assets = opts.asset_base.as_deref().map(escape).unwrap_or_default();
    let remote = if opts.remote_images { " https:" } else { "" };
    let script = image_fallback.map_or_else(String::new, |token| {
        format!(r#"<script nonce="{nonce}" src="{assets}peek.js" data-token="{token}" data-image-fallback></script>"#)
    });
    let start = match layout {
        "code" => r#"<pre class="hl">"#,
        "table" => r#"<table class="delimited"><tbody>"#,
        _ => "",
    };
    format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; base-uri 'none'; form-action 'none'; script-src 'nonce-{nonce}'; style-src 'unsafe-inline' 'self' file: {assets}; font-src 'self' file: data: {assets}; img-src 'self' file: data: {assets}{remote}">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="light dark">
<title>{title}</title>
<style>{BASE_CSS}</style>
{script}
</head><body><main class="{layout}">
{start}"#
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
