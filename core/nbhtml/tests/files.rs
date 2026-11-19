//! Files other than notebooks, through `render_file`.

use std::fmt::Write;

use nbhtml::{Options, render_file};

fn html(name: &str, bytes: &[u8]) -> String {
    let opts = Options { asset_base: Some("peek://local/_peek/".into()), ..Default::default() };
    render_file(name, bytes, &opts).expect("renders").html
}

#[test]
fn code_gets_its_grammar_from_extension_name_or_first_line() {
    let rust = html("main.rs", b"fn main() {}\n");
    assert!(rust.contains(r#"<span class="k">fn</span>"#), "{rust}");
    assert!(rust.contains("<title>main.rs</title>"));

    // Not in syntect's defaults; comes from the larger set.
    let kotlin = html("App.kt", b"fun main() {}\n");
    assert!(kotlin.contains(r#"<span class="k">fun</span>"#), "{kotlin}");

    let make = html("Makefile", b"all:\n\techo hi\n");
    assert!(make.contains(r#"<span class=""#), "Makefile is highlighted: {make}");

    let script = html("deploy", b"#!/bin/sh\nif true; then echo hi; fi\n");
    assert!(script.contains(r#"<span class="k">if</span>"#), "shebang picks shell: {script}");

    let unknown = html("notes.unknownext", b"a < b\n");
    assert!(unknown.contains("a &lt; b"));
}

#[test]
fn markdown_files_render_as_documents() {
    let md = html("README.md", b"# Title\n\nSome $x^2$ math.\n\n```rust\nfn x() {}\n```\n");
    assert!(md.contains("<h1>Title</h1>"));
    assert!(md.contains(r#"<span class="k">fn</span>"#), "fenced code highlighted");
    assert!(md.contains("katex.min.js"), "math loads KaTeX");

    let rmd = html("report.Rmd", b"```{r, echo=FALSE}\nx <- 1\n```\n");
    assert!(rmd.contains(r#"class="cell code""#) && rmd.contains("&lt;-"), "{rmd}");

    let myst = html("lesson.md", b"Intro.\n\n```{code-cell} ipython3\nprint(42)\n```\n");
    assert!(myst.contains(r#"class="cell code""#));
    assert!(myst.contains(r#"<span class="f">print</span>"#));
}

#[test]
fn percent_script_renders_code_and_markdown_cells() {
    let source = include_bytes!("samples/cells.py");
    let page = html("cells.py", source);
    assert!(page.contains("<h1>A percent script</h1>"));
    assert!(page.contains(r#"class="cell code""#));
    assert!(page.contains(r#"<span class="k">def</span>"#));
}

#[test]
fn text_decoding_and_limits() {
    let latin1 = html("old.txt", b"caf\xe9\n");
    assert!(latin1.contains("café"));

    let utf16: Vec<u8> = [0xFF, 0xFE].into_iter().chain("hé\n".encode_utf16().flat_map(u16::to_le_bytes)).collect();
    assert!(html("wide.txt", &utf16).contains("hé"));

    let binary = render_file("blob", b"\x7fELF\x00\x01\x02", &Options::default());
    assert!(matches!(binary, Err(nbhtml::Error::Binary)));

    // Minified: one line of 1 MB is shown as plain text, not highlighted.
    let minified = "var a=1;".repeat(1 << 17);
    let shown = html("app.min.js", minified.as_bytes());
    assert!(shown.contains("var a=1;var a=1;") && !shown.contains(r#"<span class="k">"#));
    assert!(shown.contains(r#"class="part long""#), "long lines wrap");

    // Only the long line is plain: the lines around it keep their colours.
    let mixed = format!("let x = 1;\n{minified}\nlet y = 2;\n");
    let shown = html("mixed.js", mixed.as_bytes());
    assert_eq!(shown.matches(r#"<span class="k">let</span>"#).count(), 2, "both short lines highlighted");

    // The parser goes over the long line: a string that goes on past it
    // ends where it should.
    let string = format!("s = \"\"\"\n{}\"\"\"\nprint(42)\n", "a".repeat(20_001));
    let shown = html("long.py", string.as_bytes());
    assert!(shown.contains(r#"<span class="f">print</span>"#), "print is code, not string");

    // 3 MB of 4-byte characters: shown in full, in parts, and no
    // character is cut where a part ends.
    let big = "😀".repeat(3 << 18) + "END";
    let shown = html("big.log", big.as_bytes());
    assert!(shown.contains("END") && !shown.contains('\u{fffd}'));
    assert!(shown.matches(r#"<span class="part"#).count() > 1);
}

#[test]
fn large_files_come_in_parts_that_join_to_one_document() {
    let mut code = String::new();
    for i in 0..40_000 {
        writeln!(code, "fn f{i}() {{ let s = \"{i}\"; }}").unwrap();
    }
    let opts =
        Options { asset_base: Some("peek://local/_peek/".into()), notify: Some("doc-1".into()), ..Default::default() };
    let parts: Vec<String> = nbhtml::render_stream("big.rs", code.as_bytes(), &opts).unwrap().map(|p| p.html).collect();
    assert!(parts.len() > 3, "{} parts", parts.len());

    // The first part opens the document and holds only the first screens;
    // it tells the web view that it is in.
    let first = &parts[0];
    assert!(first.starts_with("<!doctype html>") && first.len() < 128 << 10, "{}", first.len());
    assert_eq!(first.matches("postMessage(\"shown:doc-1\")").count(), 1);
    assert!(parts.last().unwrap().ends_with("</body></html>\n"));

    // Joined, the parts hold every line once, in order.
    let html = parts.concat();
    assert_eq!(html.matches(r#"<span class="k">fn</span>"#).count(), 40_000);
    let at = |name: &str| html.find(&format!(">{name}<")).unwrap();
    assert!(at("f0") < at("f20000") && at("f20000") < at("f39999"));
}

#[test]
fn notebooks_still_render_through_render_file() {
    let nb = br##"{"cells":[{"cell_type":"markdown","metadata":{},"source":"# Hi"}],"metadata":{},"nbformat":4,"nbformat_minor":5}"##;
    assert!(html("a.ipynb", nb).contains("<h1>Hi</h1>"));
}

#[test]
fn long_json_keeps_key_order_and_number_text() {
    let data = format!(r#"{{"zKey":1.2300e+02,"aKey": [{}0],"string":"keep ],\" here"}}"#, "1,".repeat(11_000));
    let shown = html("data.geojson", data.as_bytes());
    assert!(shown.find("zKey").unwrap() < shown.find("aKey").unwrap());
    assert!(shown.contains("1.2300e+02"));
    assert!(shown.contains("keep ],"));
    assert!(!shown.contains(r#"class="part long""#));
}

#[test]
fn ansi_log_keeps_colours_across_parts() {
    let log = format!("\x1b[31m{}\x1b[0mnormal\n", "warning <&>\n".repeat(5_000));
    let parts: Vec<_> = nbhtml::render_stream("build.log", log.as_bytes(), &Options::default()).unwrap().collect();
    assert!(parts.len() > 3);
    for part in &parts[..parts.len() - 1] {
        assert!(part.html.contains(r#"<span class="ansi-fg-1">warning &lt;&amp;&gt;"#));
    }
    assert!(parts.iter().any(|part| part.html.contains("</span>normal\n")));
}

#[test]
fn tables_keep_quoted_fields_and_limit_rows() {
    let tsv = html("data.tsv", b"A\t\"B\tC\"\t1.25\n");
    assert!(tsv.contains("<td>B\tC</td>"));
    assert!(tsv.contains(r#"<td class="number">1.25</td>"#));

    let csv = "\"A, B\",2\n".repeat(2_010);
    let parts: Vec<_> =
        nbhtml::render_stream("data.csv", csv.as_bytes(), &Options::default()).unwrap().map(|part| part.html).collect();
    assert!(parts.len() > 2);
    let output = parts.concat();
    assert_eq!(output.matches("<td>A, B</td>").count(), 2_000);
    assert!(output.contains("</table><span class=\"part note\">Showing the first 2000 rows."));
}

#[test]
fn ts_files_can_be_code_or_video() {
    let code = html("geometry.ts", include_bytes!("samples/geometry.ts"));
    assert!(code.contains(r#"<span class="k">interface</span>"#));

    // Null packets (0x47 0x1F 0xFF 0x10, then 0xFF), from the middle of a
    // packet, as a recording can start.
    let mut video = vec![0xFF; 188 * 8];
    for packet in video.as_chunks_mut::<188>().0 {
        packet[..4].copy_from_slice(&[0x47, 0x1F, 0xFF, 0x10]);
    }
    let result = render_file("video.ts", &video[50..], &Options::default());
    assert!(matches!(result, Err(nbhtml::Error::Binary)));

    // TypeScript with `G` every 188 bytes is still code.
    let code = format!("{:<187}\n", "GET();").repeat(4);
    assert!(html("api.ts", code.as_bytes()).contains("GET"));
}

#[test]
fn empty_text_files_render() {
    for name in ["main.rs", "README.md", "empty.log", "empty.tsv"] {
        let output = html(name, b"");
        assert!(output.contains(&format!("<title>{name}</title>")));
        assert!(output.ends_with("</body></html>\n"));
    }
}
