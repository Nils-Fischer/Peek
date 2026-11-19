//! Highlighting benchmark on large inputs, made from the files in
//! `tests/samples`. The inputs are made in memory each run, so the repo
//! holds no large files.
//!
//! ```sh
//! cargo run --release -p nbhtml --example bench                     # default set, 1 MB and 10 MB
//! cargo run --release -p nbhtml --example bench -- --size 50M test.php example.scss
//! cargo run --release -p nbhtml --example bench -- --all --shape plain --size 1M
//! cargo run --release -p nbhtml --example bench -- --write /tmp/peek-bench test.cpp
//! ```
//!
//! Shapes (how copies of a sample are put together):
//! - `plain`: copies separated by a blank line.
//! - `dense`: no blank lines, so the highlighter finds no place to split.
//! - `nested`: copies inside one open block (`namespace bench {`), so no
//!   part ends at top level. Only for languages with such a block.
//! - `literal`: one comment or string over all copies but the first.
//!
//! Columns, on the streaming path that Quick Look uses (`render_stream`):
//! `load` is the first render of the sample in this process (grammar
//! compile, as in a new Quick Look process). `first` is the time to the
//! first part, which Quick Look shows at once. `total` is the time to the
//! last part; `MB/s` is its speed. `parts` is the number of parts.

use std::path::{Path, PathBuf};
use std::time::Instant;

const SAMPLES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/samples");

/// The slowest grammars and the most common languages.
const DEFAULT_SET: &[&str] = &[
    "example.vue",
    "App.svelte",
    "app.tsx",
    "sample.jsx",
    "example.scss",
    "example.less",
    "ring_buffer.hpp",
    "test.cpp",
    "test.php",
    "test.java",
    "ConcurrentEffectLaws.scala",
    "syntax-test.ml",
    "FASM.asm",
    "battest.py",
    "test.jl",
    "output.rs",
    "main.go",
    "batgrep.sh",
    "test.json",
    "example.yaml",
];
const SHAPES: &[&str] = &["plain", "dense", "nested", "literal"];

struct Args {
    samples: Vec<String>,
    sizes: Vec<usize>,
    shapes: Vec<String>,
    runs: usize,
    write: Option<PathBuf>,
}

fn main() {
    let args = parse_args();
    if let Some(dir) = &args.write {
        std::fs::create_dir_all(dir).expect("create --write folder");
    }
    println!(
        "{:<28} {:<8} {:>6} {:>8} {:>8} {:>9} {:>7} {:>6}",
        "sample", "shape", "size", "load ms", "first ms", "total ms", "MB/s", "parts"
    );
    for name in &args.samples {
        let path = Path::new(SAMPLES).join(name);
        let Ok(sample) = std::fs::read_to_string(&path) else {
            eprintln!("{name}: not found or not UTF-8");
            continue;
        };
        let load = time(|| nbhtml::render_file(name, sample.as_bytes(), &options())).0;
        for shape in &args.shapes {
            for &size in &args.sizes {
                let Some(input) = make(&sample, name, shape, size) else {
                    continue;
                };
                if let Some(dir) = &args.write {
                    let (stem, suffix) = name.rfind('.').map_or((name.as_str(), ""), |dot| name.split_at(dot));
                    let file = dir.join(format!("{stem}-{shape}-{}{suffix}", label(size)));
                    std::fs::write(&file, &input).expect("write input");
                }
                let (mut first_ms, mut total_ms, mut parts) = (f64::INFINITY, f64::INFINITY, 0);
                for _ in 0..args.runs {
                    let (first, total, count) = stream(name, &input);
                    (first_ms, total_ms, parts) = (first_ms.min(first), total_ms.min(total), count);
                }
                let mbps = input.len() as f64 / f64::from(1 << 20) / (total_ms / 1000.0);
                println!(
                    "{name:<28} {shape:<8} {:>6} {load:>8.1} {first_ms:>8.1} {total_ms:>9.1} {mbps:>7.2} {parts:>6}",
                    label(input.len())
                );
            }
        }
    }
}

/// As in Quick Look.
fn options() -> nbhtml::Options {
    nbhtml::Options {
        asset_base: Some("peek://local/_peek/".into()),
        image_base: Some("peek://local/_img/".into()),
        notify: Some("bench".into()),
    }
}

/// Times to the first part and to the last, in ms, and the part count.
fn stream(name: &str, input: &str) -> (f64, f64, usize) {
    let start = Instant::now();
    let mut parts = nbhtml::render_stream(name, input.as_bytes(), &options()).expect("renders");
    let first = parts.next();
    let first_ms = start.elapsed().as_secs_f64() * 1000.0;
    let count = usize::from(first.is_some()) + parts.count();
    (first_ms, start.elapsed().as_secs_f64() * 1000.0, count)
}
/// Copies of `sample` in `shape`, to at least `size` bytes. `None`: the
/// shape does not apply to this language.
fn make(sample: &str, name: &str, shape: &str, size: usize) -> Option<String> {
    let sample = sample.trim_end_matches('\n');
    let mut out = String::with_capacity(size + sample.len() * 2);
    match shape {
        "plain" => fill(&mut out, size, sample, "\n\n"),
        "dense" => {
            let mut dense = String::new();
            for line in sample.lines().filter(|line| !line.trim().is_empty()) {
                dense.push_str(line);
                dense.push('\n');
            }
            fill(&mut out, size, dense.trim_end(), "\n");
        }
        "nested" => {
            let (open, close) = block(&ext(name))?;
            out.push_str(open);
            fill(&mut out, size, sample, "\n\n");
            out.push('\n');
            out.push_str(close);
        }
        "literal" => {
            let (open, close) = literal(&ext(name))?;
            let body = sample.replace(close.trim(), &mangle(close.trim())).replace(open.trim(), &mangle(open.trim()));
            out.push_str(sample);
            out.push_str("\n\n");
            out.push_str(open);
            fill(&mut out, size, &body, "\n\n");
            out.push('\n');
            out.push_str(close);
        }
        _ => unreachable!("checked in parse_args"),
    }
    out.push('\n');
    Some(out)
}

fn fill(out: &mut String, size: usize, part: &str, gap: &str) {
    while out.len() < size {
        out.push_str(part);
        out.push_str(gap);
    }
}

/// An open block that the copies go in.
fn block(ext: &str) -> Option<(&'static str, &'static str)> {
    Some(match ext {
        "c" | "cc" | "cpp" | "h" | "hpp" | "cs" => ("namespace bench {\n", "}"),
        "rs" => ("mod bench {\n", "}"),
        "java" | "scala" | "kt" | "swift" => ("class Bench {\n", "}"),
        "js" | "jsx" | "mjs" | "ts" | "tsx" | "go" | "php" | "css" | "scss" | "less" => ("{\n", "}"),
        "json" => ("[\n", "]"),
        _ => return None,
    })
}

/// A comment or string that spans many lines.
fn literal(ext: &str) -> Option<(&'static str, &'static str)> {
    Some(match ext {
        "c" | "cc" | "cpp" | "h" | "hpp" | "cs" | "java" | "scala" | "kt" | "swift" | "go" | "rs" | "js" | "jsx"
        | "mjs" | "ts" | "tsx" | "css" | "scss" | "less" | "php" => ("/*\n", "*/"),
        "py" | "pyi" => ("\"\"\"\n", "\"\"\""),
        "sh" | "bash" | "zsh" | "ksh" => ("cat <<'EOF'\n", "EOF"),
        "html" | "xml" | "vue" | "svelte" => ("<!--\n", "-->"),
        "jl" => ("#=\n", "=#"),
        "ml" | "mli" => ("(*\n", "*)"),
        _ => return None,
    })
}

/// `*/` → `* /`: a delimiter that no longer ends the literal.
fn mangle(delim: &str) -> String {
    let mut chars = delim.chars();
    let first = chars.next().map(String::from).unwrap_or_default();
    format!("{first} {}", chars.as_str())
}

fn ext(name: &str) -> String {
    name.rsplit_once('.').map_or("", |(_, e)| e).to_ascii_lowercase()
}

fn time<T>(f: impl FnOnce() -> T) -> (f64, T) {
    let start = Instant::now();
    let out = f();
    (start.elapsed().as_secs_f64() * 1000.0, out)
}

fn label(bytes: usize) -> String {
    let mb = bytes as f64 / f64::from(1 << 20);
    if mb >= 1.0 { format!("{mb:.0}M") } else { format!("{}K", bytes >> 10) }
}

fn parse_size(s: &str) -> usize {
    let (num, unit) = s.split_at(s.find(|c: char| c.is_alphabetic()).unwrap_or(s.len()));
    let n: usize = num.parse().unwrap_or_else(|_| usage(&format!("bad size {s}")));
    n * match unit.to_ascii_uppercase().as_str() {
        "" | "B" => 1,
        "K" => 1 << 10,
        "M" => 1 << 20,
        "G" => 1 << 30,
        _ => usage(&format!("bad size {s}")),
    }
}

fn parse_args() -> Args {
    let mut args = Args {
        samples: Vec::new(),
        sizes: vec![1 << 20, 10 << 20],
        shapes: SHAPES.iter().map(std::string::ToString::to_string).collect(),
        runs: 1,
        write: None,
    };
    let mut all = false;
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut value = || it.next().unwrap_or_else(|| usage(&format!("{arg} needs a value")));
        match arg.as_str() {
            "--size" => args.sizes = value().split(',').map(parse_size).collect(),
            "--shape" => {
                args.shapes = value().split(',').map(String::from).collect();
                if let Some(bad) = args.shapes.iter().find(|s| !SHAPES.contains(&s.as_str())) {
                    usage(&format!("unknown shape {bad}"));
                }
            }
            "--runs" => args.runs = value().parse().unwrap_or_else(|_| usage("bad --runs")),
            "--write" => args.write = Some(PathBuf::from(value())),
            "--all" => all = true,
            "-h" | "--help" => usage(""),
            name if name.starts_with('-') => usage(&format!("unknown option {name}")),
            name => args.samples.push(name.to_string()),
        }
    }
    if all {
        let mut names: Vec<String> = std::fs::read_dir(SAMPLES)
            .expect("samples folder")
            .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
            .filter(|name| !name.starts_with("LICENSE") && !is_document(name))
            .collect();
        names.sort();
        args.samples = names;
    } else if args.samples.is_empty() {
        args.samples = DEFAULT_SET.iter().map(std::string::ToString::to_string).collect();
    }
    args
}

fn is_document(name: &str) -> bool {
    matches!(ext(name).as_str(), "ipynb" | "md" | "markdown" | "mdown" | "mkd" | "mdx" | "rmd" | "qmd")
}

fn usage(error: &str) -> ! {
    if !error.is_empty() {
        eprintln!("bench: {error}");
    }
    eprintln!(
        "usage: bench [--size 1M,10M] [--shape {}] [--runs N] [--write DIR] [--all | SAMPLE...]",
        SHAPES.join(",")
    );
    std::process::exit(if error.is_empty() { 0 } else { 2 })
}
