//! The parts of the Jupyter notebook format (nbformat 4) that Peek shows.
//! Lenient: unknown cell types, output types and stream names do not fail
//! the whole notebook.

use std::collections::HashMap;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

#[derive(Debug)]
pub struct Notebook {
    pub cells: Vec<Cell>,
    pub metadata: NotebookMetadata,
}

impl Notebook {
    pub fn parse(json: &str) -> serde_json::Result<Self> {
        #[derive(Deserialize)]
        struct File {
            #[serde(default)]
            nbformat: Value,
            cells: Option<Vec<Cell>>,
            #[serde(default, deserialize_with = "first_sheet")]
            worksheets: Option<Sheet<Value>>,
            #[serde(default)]
            metadata: NotebookMetadata,
        }

        let File { nbformat, cells, worksheets, metadata } = serde_json::from_str(json)?;
        let cells = if nbformat.as_u64() == Some(3) {
            let mut cells = worksheets.map_or(Value::Array(Vec::new()), |sheet| sheet.cells);
            if let Some(cells) = cells.as_array_mut() {
                for cell in cells {
                    upgrade_cell(cell);
                }
            }
            serde_json::from_value(cells)?
        } else {
            cells.ok_or_else(|| serde::de::Error::missing_field("cells"))?
        };
        Ok(Self { cells, metadata })
    }
}

/// The cells of an nbformat 3 worksheet.
#[derive(Deserialize)]
pub(crate) struct Sheet<T> {
    #[serde(default)]
    pub cells: T,
}

/// The first worksheet of an nbformat 3 notebook. Peek shows only that one;
/// the others are skipped without being kept in memory.
pub(crate) fn first_sheet<'de, D, T>(d: D) -> Result<Option<Sheet<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    struct First<T>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de> + Default> serde::de::Visitor<'de> for First<T> {
        type Value = Option<Sheet<T>>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a list of worksheets")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let first = seq.next_element()?;
            while seq.next_element::<serde::de::IgnoredAny>()?.is_some() {}
            Ok(first)
        }
        fn visit_unit<E>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
        // Any other type (such as a stray field in a v4 file): no worksheet.
        fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            while map.next_entry::<serde::de::IgnoredAny, serde::de::IgnoredAny>()?.is_some() {}
            Ok(None)
        }
        fn visit_bool<E>(self, _: bool) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_i64<E>(self, _: i64) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_u64<E>(self, _: u64) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_f64<E>(self, _: f64) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_str<E>(self, _: &str) -> Result<Self::Value, E> {
            Ok(None)
        }
    }
    d.deserialize_any(First(std::marker::PhantomData))
}

/// Most cells a script may split into; a file with more shows as plain
/// code, so that marker lines alone cannot make a huge page.
const SCRIPT_CELLS: usize = 2_000;

/// Read a script whose top-level comments mark cells (Jupytext's percent
/// format: `# %%`, `# %% [markdown]`, `# %% Title [markdown]`). In Python,
/// marker lines inside triple-quoted strings do not count.
pub(crate) fn percent_script(ext: &str, text: &str) -> Option<Notebook> {
    let lang = match ext {
        "py" | "pyw" | "pyi" => "python",
        "r" => "r",
        "jl" => "julia",
        "sh" | "bash" | "zsh" => "bash",
        "rb" => "ruby",
        "ps1" => "powershell",
        _ => return None,
    };
    let marker = |line: &str| {
        let tail = line.strip_prefix("# %%")?;
        if !tail.is_empty() && !tail.starts_with(char::is_whitespace) {
            return None;
        }
        Some(tail.split_whitespace().any(|word| matches!(word, "[markdown]" | "[md]")))
    };
    let mut string: Option<u8> = None;
    let mut offset = 0;
    let mut start = 0;
    let mut kind = None;
    let mut cells = Vec::new();
    let push = |cells: &mut Vec<Cell>, source: &str, markdown: bool| {
        let cell = script_cell(source, markdown);
        if let Cell::Code { source, .. } | Cell::Markdown { source, .. } = &cell
            && !source.trim().is_empty()
        {
            cells.push(cell);
        }
    };
    for line in text.split_inclusive('\n') {
        if string.is_none()
            && let Some(markdown) = marker(line)
        {
            push(&mut cells, &text[start..offset], kind.unwrap_or(false));
            if cells.len() > SCRIPT_CELLS {
                return None;
            }
            start = offset + line.len();
            kind = Some(markdown);
        } else if lang == "python" {
            string = python_strings(line, string);
        }
        offset += line.len();
    }
    push(&mut cells, &text[start..], kind?);
    if cells.len() > SCRIPT_CELLS {
        return None;
    }
    let metadata =
        NotebookMetadata { language_info: Some(LanguageInfo { name: lang.into() }), ..NotebookMetadata::default() };
    Some(Notebook { cells, metadata })
}

/// The quote byte of the triple-quoted Python string that is open after
/// `line`, given the one open before it. One pass over the line; it skips
/// one-line strings, escapes and comments. Approximate, but enough to find
/// marker lines in strings.
fn python_strings(line: &str, mut open: Option<u8>) -> Option<u8> {
    let b = line.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        match open {
            Some(_) if c == b'\\' => i += 2,
            Some(q) if b[i..].starts_with(&[q, q, q]) => {
                open = None;
                i += 3;
            }
            None if c == b'#' => return None,
            None if c == b'"' || c == b'\'' => {
                if b[i..].starts_with(&[c, c, c]) {
                    open = Some(c);
                    i += 3;
                } else {
                    i += 1;
                    while i < b.len() && b[i] != c && b[i] != b'\n' {
                        i += if b[i] == b'\\' { 2 } else { 1 };
                    }
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }
    open
}

fn script_cell(source: &str, markdown: bool) -> Cell {
    if markdown {
        let source = source
            .split_inclusive('\n')
            .map(|line| {
                line.strip_prefix("# ")
                    .unwrap_or_else(|| if line.trim_end_matches(['\r', '\n']) == "#" { &line[1..] } else { line })
            })
            .collect();
        Cell::Markdown { source, attachments: HashMap::new() }
    } else {
        Cell::Code { source: source.into(), outputs: Vec::new(), execution_count: None }
    }
}

fn upgrade_cell(cell: &mut Value) {
    let Some(cell) = cell.as_object_mut() else {
        return;
    };
    match cell.get("cell_type").and_then(Value::as_str) {
        Some("code") => {
            let input = cell.remove("input").unwrap_or_else(|| "".into());
            cell.insert("source".into(), input);
            rename(cell, "prompt_number", "execution_count");
            if let Some(outputs) = cell.get_mut("outputs").and_then(Value::as_array_mut) {
                for output in outputs.iter_mut().filter_map(Value::as_object_mut) {
                    upgrade_output(output);
                }
            }
        }
        Some("heading") => {
            let level = cell.get("level").and_then(Value::as_u64).unwrap_or(1).clamp(1, 6);
            let source = cell.get("source").and_then(join).unwrap_or_default();
            let heading = source.lines().collect::<Vec<_>>().join(" ");
            cell.insert("cell_type".into(), "markdown".into());
            cell.insert("source".into(), format!("{} {heading}", "#".repeat(level as usize)).into());
        }
        // Raw HTML is valid Markdown; it is cleaned like any Markdown cell.
        Some("html") => {
            cell.insert("cell_type".into(), "markdown".into());
        }
        _ => {}
    }
}

/// nbformat 3 short output keys and their MIME types. Keys that are
/// already MIME types (`text/html`) are kept as they are.
const SHORT_KEYS: [(&str, &str); 9] = [
    ("png", "image/png"),
    ("jpeg", "image/jpeg"),
    ("svg", "image/svg+xml"),
    ("html", "text/html"),
    ("latex", "text/latex"),
    ("text", "text/plain"),
    ("javascript", "application/javascript"),
    ("json", "application/json"),
    ("pdf", "application/pdf"),
];

fn upgrade_output(output: &mut serde_json::Map<String, Value>) {
    match output.get("output_type").and_then(Value::as_str) {
        Some("pyout" | "display_data") => {
            if output["output_type"] == "pyout" {
                output.insert("output_type".into(), "execute_result".into());
                rename(output, "prompt_number", "execution_count");
            }
            let mut data = serde_json::Map::new();
            for (key, mime) in SHORT_KEYS {
                if let Some(value) = output.remove(key) {
                    data.insert(mime.into(), value);
                }
                if let Some(metadata) = output.get_mut("metadata").and_then(Value::as_object_mut) {
                    rename(metadata, key, mime);
                }
            }
            let mimes: Vec<String> = output.keys().filter(|key| key.contains('/')).cloned().collect();
            for mime in mimes {
                if let Some(value) = output.remove(&mime) {
                    data.insert(mime, value);
                }
            }
            output.insert("data".into(), Value::Object(data));
        }
        Some("pyerr") => {
            output.insert("output_type".into(), "error".into());
        }
        Some("stream") => rename(output, "stream", "name"),
        _ => {}
    }
}

fn rename(map: &mut serde_json::Map<String, Value>, from: &str, to: &str) {
    if let Some(value) = map.remove(from) {
        map.insert(to.into(), value);
    }
}

#[derive(Debug, Default, Deserialize)]
pub struct NotebookMetadata {
    pub kernelspec: Option<KernelSpec>,
    pub language_info: Option<LanguageInfo>,
}

#[derive(Debug, Deserialize)]
pub struct KernelSpec {
    pub language: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct LanguageInfo {
    pub name: String,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "cell_type", rename_all = "lowercase")]
pub enum Cell {
    Code {
        #[serde(deserialize_with = "multiline")]
        source: String,
        #[serde(default)]
        outputs: Vec<Output>,
        #[serde(default)]
        execution_count: Option<u64>,
    },
    Markdown {
        #[serde(deserialize_with = "multiline")]
        source: String,
        /// Images pasted into the cell, linked as `attachment:<name>`.
        #[serde(default, deserialize_with = "lenient")]
        attachments: HashMap<String, MimeBundle>,
    },
    Raw {
        #[serde(deserialize_with = "multiline")]
        source: String,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "output_type", rename_all = "snake_case")]
pub enum Output {
    Stream {
        #[serde(default)]
        name: StreamName,
        #[serde(deserialize_with = "multiline")]
        text: String,
    },
    ExecuteResult {
        #[serde(default, deserialize_with = "lenient")]
        data: MimeBundle,
        #[serde(default, deserialize_with = "lenient")]
        metadata: HashMap<String, Value>,
        #[serde(default)]
        execution_count: Option<u64>,
    },
    #[serde(alias = "update_display_data")]
    DisplayData {
        #[serde(default, deserialize_with = "lenient")]
        data: MimeBundle,
        #[serde(default, deserialize_with = "lenient")]
        metadata: HashMap<String, Value>,
    },
    Error {
        #[serde(default)]
        ename: String,
        #[serde(default)]
        evalue: String,
        #[serde(default)]
        traceback: Vec<String>,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StreamName {
    #[default]
    Stdout,
    Stderr,
    #[serde(other)]
    Other,
}

/// MIME type → content. Text may be stored as one string or as a list of
/// lines; images are base64 text.
#[derive(Debug, Default, Deserialize)]
#[serde(transparent)]
pub struct MimeBundle(HashMap<String, Value>);

impl MimeBundle {
    pub fn text(&self, mime: &str) -> Option<String> {
        self.0.get(mime).and_then(join)
    }

    pub fn mimes(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }

    pub fn image_alt(&self) -> String {
        const LIMIT: usize = 1024;
        let Some(value) = self.0.get("text/plain") else {
            return String::new();
        };
        let parts = value.as_array().map_or(std::slice::from_ref(value), Vec::as_slice);
        let mut alt = String::new();
        for text in parts.iter().filter_map(Value::as_str) {
            let end = text.floor_char_boundary(LIMIT - alt.len());
            alt.push_str(&text[..end]);
            if end < text.len() || alt.len() == LIMIT {
                break;
            }
        }
        alt
    }
}

/// Largest width or height Peek puts on an image, in CSS pixels. Sizes come
/// from the notebook, which is untrusted.
pub const MAX_SIDE: u32 = 16_384;

/// Displayed size of an image output, from output metadata such as
/// `{"image/png": {"width": 400, "height": 300}}` (IPython's retina figures).
/// Either side may be missing; each is clamped to `1..=MAX_SIDE`.
pub fn image_size(metadata: &HashMap<String, Value>, mime: &str) -> (Option<u32>, Option<u32>) {
    let side = |key: &str| {
        let v = metadata.get(mime)?.get(key)?.as_f64()?;
        (v >= 1.0).then(|| v.min(f64::from(MAX_SIDE)) as u32)
    };
    (side("width"), side("height"))
}

pub(crate) fn join(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Array(parts) => Some(parts.iter().filter_map(Value::as_str).collect()),
        _ => None,
    }
}

/// A field of the wrong type (such as `null`) becomes its default instead
/// of failing the whole notebook.
fn lenient<'de, D: Deserializer<'de>, T: DeserializeOwned + Default>(d: D) -> Result<T, D::Error> {
    Ok(T::deserialize(Value::deserialize(d)?).unwrap_or_default())
}

fn multiline<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let v = Value::deserialize(d)?;
    join(&v).ok_or_else(|| serde::de::Error::custom("expected a string or a list of strings"))
}
