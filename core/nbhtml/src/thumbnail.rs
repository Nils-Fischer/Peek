use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ipynb::{NotebookMetadata, Sheet, first_sheet, join};
use crate::{BASE_CSS, decode, highlight, is_mpeg_ts, metadata_language};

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
        let classes = "csnkftvghid".chars().map(|class| {
            Some((class, colour(&format!("hl-{class}"))?))
        }).collect::<Option<_>>()?;
        Some(Self { background: colour("bg")?, foreground: colour("fg")?, classes })
    }
}

/// What a notebook thumbnail draws: cell types and sources. Outputs and
/// metadata other than the language are skipped, not kept in memory.
#[derive(Deserialize)]
struct SourceFile {
    #[serde(default)]
    cells: Vec<SourceCell>,
    #[serde(default, deserialize_with = "first_sheet")]
    worksheets: Option<Sheet<Vec<SourceCell>>>,
    #[serde(default)]
    metadata: NotebookMetadata,
}

#[derive(Deserialize)]
struct SourceCell {
    #[serde(default)]
    cell_type: String,
    #[serde(default)]
    source: Value,
    /// nbformat 3 code cells.
    #[serde(default)]
    input: Value,
}

/// Return up to 40 source lines with highlight classes and preview colours.
pub fn thumbnail_json(name: &str, bytes: &[u8]) -> Option<String> {
    let ext = name.rsplit_once('.').map_or("", |(_, ext)| ext).to_ascii_lowercase();
    let lines = if ext == "ipynb" {
        if bytes.len() > NOTEBOOK_LIMIT {
            return None;
        }
        let notebook: SourceFile = serde_json::from_str(&String::from_utf8_lossy(bytes)).ok()?;
        let lang = metadata_language(&notebook.metadata);
        let cells = match notebook.worksheets {
            Some(sheet) if notebook.cells.is_empty() => sheet.cells,
            _ => notebook.cells,
        };
        let mut lines = Vec::new();
        for cell in &cells {
            let source = join(if cell.source.is_null() { &cell.input } else { &cell.source }).unwrap_or_default();
            let lang = match cell.cell_type.as_str() {
                "code" => lang.as_str(),
                "markdown" | "heading" => "markdown",
                "raw" | "html" => "",
                _ => continue,
            };
            let source = &source;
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
        if matches!(ext.as_str(), "md" | "markdown" | "mdown" | "mkd" | "mdx" | "rmd" | "qmd") {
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
