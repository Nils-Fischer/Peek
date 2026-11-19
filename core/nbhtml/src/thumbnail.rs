use std::collections::BTreeMap;

use serde::de::{Deserializer, IgnoredAny, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};

use crate::ipynb::{NotebookMetadata, Sheet, first_sheet};
use crate::{BASE_CSS, decode, highlight, is_mpeg_ts, markdown, metadata_language};

const LINES: usize = 40;
const TEXT_LIMIT: usize = 128 << 10;
const NOTEBOOK_LIMIT: usize = 16 << 20;

#[derive(Serialize)]
pub(crate) struct Run {
    text: String,
    class: &'static str,
}

impl Run {
    pub(crate) fn new(text: &str, class: &'static str) -> Self {
        Self { text: text.into(), class }
    }

    pub(crate) fn append(runs: &mut Vec<Self>, text: &str, class: &'static str) {
        if text.is_empty() {
            return;
        }
        if let Some(last) = runs.last_mut().filter(|run| run.class == class) {
            last.text.push_str(text);
        } else {
            runs.push(Self::new(text, class));
        }
    }
}

#[derive(Serialize)]
struct Thumbnail {
    lines: Vec<Vec<Run>>,
    light: Palette,
    dark: Palette,
}

#[derive(Serialize)]
struct Palette {
    background: u32,
    foreground: u32,
    classes: BTreeMap<char, u32>,
}

impl Palette {
    fn from_css(css: &str) -> Option<Self> {
        let colour = |name: &str| {
            let value = css.split_once(&format!("--{name}:"))?.1.trim_start().strip_prefix('#')?;
            u32::from_str_radix(value.get(..6)?, 16).ok()
        };
        let classes =
            "csnkftvghid".chars().map(|class| Some((class, colour(&format!("hl-{class}"))?))).collect::<Option<_>>()?;
        Some(Self { background: colour("bg")?, foreground: colour("fg")?, classes })
    }
}

/// What a notebook thumbnail draws: cell types and sources. Outputs,
/// metadata other than the language, and cells after `THUMB_CELLS` are
/// skipped, not kept in memory.
#[derive(Deserialize)]
struct SourceFile {
    #[serde(default)]
    cells: SourceCells,
    #[serde(default, deserialize_with = "first_sheet")]
    worksheets: Option<Sheet<SourceCells>>,
    #[serde(default)]
    metadata: NotebookMetadata,
}

/// Cells with text that a thumbnail reads: more than 40 lines need.
const THUMB_CELLS: usize = 64;
/// Bytes kept of each source: more than 40 lines need.
const SOURCE_BYTES: usize = 16 << 10;

#[derive(Default)]
struct SourceCells(Vec<SourceCell>);

impl<'de> Deserialize<'de> for SourceCells {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Cells;
        impl<'de> Visitor<'de> for Cells {
            type Value = SourceCells;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a list of cells")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<SourceCells, A::Error> {
                let mut cells = Vec::new();
                while cells.len() < THUMB_CELLS {
                    match seq.next_element::<SourceCell>()? {
                        Some(cell) if !(cell.source.trim().is_empty() && cell.input.trim().is_empty()) => {
                            cells.push(cell);
                        }
                        Some(_) => {}
                        None => return Ok(SourceCells(cells)),
                    }
                }
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(SourceCells(cells))
            }
        }
        d.deserialize_seq(Cells)
    }
}

#[derive(Deserialize)]
struct SourceCell {
    #[serde(default)]
    cell_type: String,
    #[serde(default, deserialize_with = "source_text")]
    source: String,
    /// nbformat 3 code cells.
    #[serde(default, deserialize_with = "source_text")]
    input: String,
}

/// A cell source (a string or a list of strings), joined while it is read
/// and cut at `SOURCE_BYTES`. Other types give an empty text.
fn source_text<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    struct Text;
    impl<'de> Visitor<'de> for Text {
        type Value = String;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a string or a list of strings")
        }
        fn visit_str<E>(self, v: &str) -> Result<String, E> {
            Ok(v[..v.floor_char_boundary(SOURCE_BYTES)].to_string())
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<String, A::Error> {
            let mut text = String::new();
            // One part at a time: only the joined text stays.
            while let Some(part) = seq.next_element::<serde_json::Value>()? {
                if let Some(part) = part.as_str() {
                    let room = SOURCE_BYTES.saturating_sub(text.len());
                    text.push_str(&part[..part.floor_char_boundary(room)]);
                }
            }
            Ok(text)
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<String, A::Error> {
            while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
            Ok(String::new())
        }
        fn visit_unit<E>(self) -> Result<String, E> {
            Ok(String::new())
        }
        fn visit_bool<E>(self, _: bool) -> Result<String, E> {
            Ok(String::new())
        }
        fn visit_i64<E>(self, _: i64) -> Result<String, E> {
            Ok(String::new())
        }
        fn visit_u64<E>(self, _: u64) -> Result<String, E> {
            Ok(String::new())
        }
        fn visit_f64<E>(self, _: f64) -> Result<String, E> {
            Ok(String::new())
        }
    }
    d.deserialize_any(Text)
}

/// Return up to 40 source lines with highlight classes and preview colours.
#[must_use]
pub fn thumbnail_json(name: &str, bytes: &[u8]) -> Option<String> {
    let ext = name.rsplit_once('.').map_or("", |(_, ext)| ext).to_ascii_lowercase();
    let lines = if ext == "ipynb" {
        if bytes.len() > NOTEBOOK_LIMIT {
            return None;
        }
        let notebook: SourceFile = serde_json::from_str(&String::from_utf8_lossy(bytes)).ok()?;
        let lang = metadata_language(&notebook.metadata);
        let cells = match notebook.worksheets {
            Some(sheet) if notebook.cells.0.is_empty() => sheet.cells.0,
            _ => notebook.cells.0,
        };
        let mut lines = Vec::new();
        for cell in &cells {
            let source = if cell.source.is_empty() { &cell.input } else { &cell.source };
            let lang = match cell.cell_type.as_str() {
                "code" => lang.as_str(),
                "markdown" | "heading" => "markdown",
                "raw" | "html" => "",
                _ => continue,
            };
            if source.trim().is_empty() {
                continue;
            }
            if !lines.is_empty() {
                lines.push(Vec::new());
            }
            lines.extend(highlight::thumbnail_cell(source, lang, LINES - lines.len()));
            if lines.len() >= LINES - 1 {
                break;
            }
        }
        lines
    } else {
        if ext == "ts" && is_mpeg_ts(bytes) {
            return None;
        }
        let source = decode(&bytes[..bytes.len().min(TEXT_LIMIT)])?;
        if markdown::is_markdown(&ext) {
            highlight::thumbnail_cell(&source, "markdown", LINES)
        } else {
            highlight::thumbnail_file(&source, name, LINES)
        }
    };
    if lines.is_empty() {
        return None;
    }
    let (light, dark) = BASE_CSS.split_once("@media (prefers-color-scheme: dark)")?;
    let thumbnail = Thumbnail { lines, light: Palette::from_css(light)?, dark: Palette::from_css(dark)? };
    serde_json::to_string(&thumbnail).ok()
}
