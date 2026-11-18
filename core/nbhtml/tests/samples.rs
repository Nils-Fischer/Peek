//! Every sample file in `tests/samples` renders, and code is highlighted.

use std::path::{Path, PathBuf};

use nbhtml::{Options, render_file};

const SAMPLES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/samples");

/// Extensions that Quick Look sends to Peek through a system type
/// (`QLSupportedContentTypes` in apple/project.yml).
const SYSTEM_EXTENSIONS: &[&str] = &[
    "md", "markdown", "json", "geojson", "yaml", "yml", "toml", "cfg", "xml", "ini", "log", "diff",
    "patch", "tsv", "py", "swift", "c", "h", "cc", "cpp", "hpp", "m", "mm", "js", "mjs", "tsx",
    "sh", "bash", "zsh", "ksh", "csh", "pl", "pm", "rb", "php", "r", "java", "sql", "proto", "css",
    "s", "mk", "ipynb", "plist", "ts",
];

/// Every file in the folder except the notes about it (the licenses of
/// the files taken from other projects).
fn all_samples() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(SAMPLES)
        .expect("samples folder")
        .map(|entry| entry.expect("entry").path())
        .filter(|path| !path.file_name().unwrap().to_string_lossy().starts_with("LICENSE"))
        .collect();
    out.sort();
    out
}

fn extension(path: &Path) -> String {
    let name = path.file_name().unwrap().to_string_lossy();
    name.rsplit_once('.')
        .map_or("", |(_, e)| e)
        .to_ascii_lowercase()
}

#[test]
fn every_sample_renders_and_code_is_highlighted() {
    let opts = Options {
        asset_base: Some("peek://local/_peek/".into()),
        ..Default::default()
    };
    let mut failures = Vec::new();
    for path in all_samples() {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let bytes = std::fs::read(&path).unwrap();
        let shown = path.strip_prefix(SAMPLES).unwrap().display().to_string();
        let html = match render_file(&name, &bytes, &opts) {
            Ok(r) => r.html,
            Err(e) => {
                failures.push(format!("{shown}: {e}"));
                continue;
            }
        };
        let ok = match extension(&path).as_str() {
            "ipynb" => html.contains(r#"class="cell"#),
            "tsv" | "csv" => html.contains(r#"<table class="delimited">"#),
            "md" | "markdown" | "mdown" | "mkd" | "mdx" | "rmd" | "qmd" => {
                html.contains(r#"<div class="md">"#)
            }
            // A span with one of the highlight classes (highlight.rs).
            _ => html.contains(r#"<pre class="hl">"#)
                && "csnkftvghid".chars().any(|c| html.contains(&format!(r#"<span class="{c}">"#))),
        };
        if !ok {
            failures.push(format!("{shown}: no grammar found"));
        }
    }
    assert!(
        failures.is_empty(),
        "{} samples failed:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// Each supported extension has at least one sample.
#[test]
fn every_supported_extension_has_a_sample() {
    let project = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../apple/project.yml"
    ))
    .unwrap();
    let mut wanted: Vec<String> = SYSTEM_EXTENSIONS.iter().map(|e| e.to_string()).collect();
    // The imported types' `public.filename-extension: [ … ]` lists.
    for list in project.split("public.filename-extension: [").skip(1) {
        let list = &list[..list.find(']').unwrap()];
        wanted.extend(
            list.split(',')
                .map(|e| e.trim().to_ascii_lowercase())
                .filter(|e| !e.is_empty()),
        );
    }
    let have: Vec<String> = all_samples()
        .iter()
        .flat_map(|p| {
            [
                extension(p),
                p.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .to_ascii_lowercase(),
            ]
        })
        .collect();
    let missing: Vec<&String> = wanted.iter().filter(|e| !have.contains(e)).collect();
    assert!(missing.is_empty(), "no sample for: {missing:?}");
}
