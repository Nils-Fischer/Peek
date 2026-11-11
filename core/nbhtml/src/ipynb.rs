//! The parts of the Jupyter notebook format (nbformat 4) that Peek shows.
//! Lenient: unknown cell types, output types and stream names do not fail
//! the whole notebook.

use std::collections::HashMap;

use serde::{Deserialize, Deserializer};
use serde_json::Value;

#[derive(Debug, Deserialize)]
pub struct Notebook {
    pub cells: Vec<Cell>,
    #[serde(default)]
    pub metadata: NotebookMetadata,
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
        #[serde(default)]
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
        data: MimeBundle,
        #[serde(default)]
        metadata: HashMap<String, Value>,
        #[serde(default)]
        execution_count: Option<u64>,
    },
    #[serde(alias = "update_display_data")]
    DisplayData {
        data: MimeBundle,
        #[serde(default)]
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
}

/// Displayed size of an image output, from output metadata such as
/// `{"image/png": {"width": 400, "height": 300}}` (IPython's retina figures).
pub fn image_size(metadata: &HashMap<String, Value>, mime: &str) -> Option<(u64, Option<u64>)> {
    let own = metadata.get(mime)?;
    let width = own.get("width")?.as_u64()?;
    Some((width, own.get("height").and_then(Value::as_u64)))
}

fn join(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Array(parts) => Some(parts.iter().filter_map(Value::as_str).collect()),
        _ => None,
    }
}

fn multiline<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let v = Value::deserialize(d)?;
    join(&v).ok_or_else(|| serde::de::Error::custom("expected a string or a list of strings"))
}
