use std::collections::BTreeMap;

use serde::Serialize;

use crate::{BASE_CSS, Cell, Notebook, decode, highlight, is_mpeg_ts, notebook_language};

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

/// Return up to 40 source lines with highlight classes and preview colours.
pub fn thumbnail_json(name: &str, bytes: &[u8]) -> Option<String> {
    let ext = name.rsplit_once('.').map_or("", |(_, ext)| ext).to_ascii_lowercase();
    let lines = if ext == "ipynb" {
        if bytes.len() > NOTEBOOK_LIMIT {
            return None;
        }
        let nb = Notebook::parse(&String::from_utf8_lossy(bytes)).ok()?;
        let lang = notebook_language(&nb);
        let mut lines = Vec::new();
        for cell in &nb.cells {
            let (source, lang) = match cell {
                Cell::Code { source, .. } => (source, lang.as_str()),
                Cell::Markdown { source, .. } => (source, "markdown"),
                Cell::Raw { source } => (source, ""),
                Cell::Unknown => continue,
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
