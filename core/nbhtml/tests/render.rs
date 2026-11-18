//! Render the executed sample notebook (scripts/make_sample.py) end to end.

use nbhtml::{Options, render_notebook};

const SAMPLE: &str = include_str!("fixtures/sample.ipynb");

fn render() -> String {
    let opts = Options { asset_base: Some("file:///assets/".into()), ..Default::default() };
    render_notebook(SAMPLE, &opts).expect("sample renders")
}

#[test]
fn math_is_left_for_katex_in_markdown_and_outputs() {
    let html = render();
    assert!(html.contains(r#"<span class="math">\(e^{i\pi} + 1 = 0\)</span>"#));
    assert!(html.contains(r#"<span class="math display">\["#));
    // IPython Math() output arrives as text/latex `$$…$$`
    assert!(html.contains(r#"<div class="latex">\[\displaystyle \sum_{n=1}"#));
}

#[test]
fn code_and_fenced_blocks_are_highlighted() {
    let html = render();
    assert!(html.contains(r#"<span class="k">import</span>"#));
    assert!(html.contains("fenced code"));
}

#[test]
fn rich_outputs_are_embedded_inline() {
    let html = render();
    assert!(html.contains(r#"src="data:image/png;base64,iVBOR"#), "matplotlib PNG");
    assert!(html.contains(r#"src="data:image/svg+xml;base64,"#), "SVG as <img>");
    assert!(html.contains(r#"<table border="1" class="dataframe">"#), "pandas HTML");
}

#[test]
fn streams_merge_and_progress_bars_collapse() {
    let html = render();
    assert!(html.contains("<pre>progress 5/5\n</pre>"));
    assert!(!html.contains("progress 4/5"));
    assert!(html.contains(r#"class="output stream stderr"><pre>a warning"#));
}

#[test]
fn ansi_tracebacks_become_styled_spans() {
    let html = render();
    assert!(!html.contains('\x1b'));
    assert!(html.contains(r#"<span class="ansi-fg-1">ZeroDivisionError</span>"#));
}

#[test]
fn only_our_scripts_may_run() {
    let html = render();
    let nonce = html
        .split("'nonce-")
        .nth(1)
        .and_then(|s| s.split('\'').next())
        .expect("CSP with nonce");
    let ours = format!(r#"nonce="{nonce}""#);
    assert_eq!(html.matches(&ours).count(), 3, "katex, auto-render, peek.js");
    // The notebook's own <script> is present but carries no nonce.
    assert!(html.contains("<script>document.body.dataset.pwned = 1</script>"));
    // Fresh nonce per render.
    assert!(!render().contains(&ours));
}

#[test]
fn katex_loads_only_when_there_is_math() {
    let nb = r##"{"cells":[{"cell_type":"markdown","metadata":{},"source":"# No math"}],
        "metadata":{},"nbformat":4,"nbformat_minor":5}"##;
    let opts = Options { asset_base: Some("file:///assets/".into()), ..Default::default() };
    let html = render_notebook(nb, &opts).unwrap();
    assert!(!html.contains("katex"));
    assert!(render().contains("katex.min.js"));

    // Math that only peek.js finds: inside raw HTML, and behind an entity.
    for source in [
        r"<div>$$x^2$$</div>",
        r"<p>&#92;(x^2&#92;)</p>",
        r"<p>&#X5C;(x^2&#X5C;)</p>",
        r"<p>&#092;(x^2&#092;)</p>",
        r"<p>&#x05c;(x^2&#x05c;)</p>",
    ] {
        let nb = serde_json::json!({
            "cells": [{"cell_type": "markdown", "metadata": {}, "source": source}],
            "metadata": {}, "nbformat": 4, "nbformat_minor": 5,
        });
        let html = render_notebook(&nb.to_string(), &opts).unwrap();
        assert!(html.contains("katex.min.js"), "{source}");
    }
}

/// Big cells are highlighted in parallel chunks, cut after a blank line.
/// The filler has no blank lines, so the first cut is inside the string,
/// which must stay a string.
#[test]
fn big_cells_highlight_like_one_pass() {
    let filler = "x = 1\n".repeat(1000);
    let code = format!("{filler}s = \"\"\"\n\nINSIDE_STRING\n\"\"\"\n\n{filler}y = 2\n");
    let nb = serde_json::json!({
        "cells": [{"cell_type": "code", "metadata": {}, "source": code, "outputs": [], "execution_count": 1}],
        "metadata": {"language_info": {"name": "python"}}, "nbformat": 4, "nbformat_minor": 5,
    });
    let html = render_notebook(&nb.to_string(), &Options::default()).unwrap();
    assert!(html.contains("INSIDE_STRING"));
    let inside = html.split("INSIDE_STRING").next().unwrap();
    assert!(inside.rfind(r#"<span class="s">"#) > inside.rfind("</span>"), "INSIDE_STRING is in a string span");
    assert!(html.contains(r#"<span class="n">2</span>"#), "code after the string is code again");
}

/// Quick Look makes no network requests; the app may load web images.
#[test]
fn web_images_load_only_when_allowed() {
    let nb = serde_json::json!({
        "cells": [{"cell_type": "markdown", "metadata": {}, "source": "![a plot](https://example.com/p.png)"}],
        "metadata": {}, "nbformat": 4, "nbformat_minor": 5,
    })
    .to_string();
    let preview = render_notebook(&nb, &Options::default()).unwrap();
    assert!(!preview.contains("<img"));
    assert!(preview.contains(r#"<span class="img-blocked" title="https://example.com/p.png">a plot</span>"#));

    let app = render_notebook(&nb, &Options { remote_images: true, ..Default::default() }).unwrap();
    assert!(app.contains(r#"<img src="https://example.com/p.png" alt="a plot""#));
    let img_src = app.split("img-src").nth(1).and_then(|s| s.split('"').next()).unwrap();
    assert!(img_src.contains("https:"));
}

/// Jupyter's Python cells are IPython: magics and shell lines are not Python.
#[test]
fn ipython_magics_are_highlighted() {
    let cells = [
        "%matplotlib inline\n!pip install numpy\nfiles = !ls\ns = \"\"\"\n%not_magic\n\"\"\"\n",
        "%%bash\necho hi\n",
        "%%writefile q.sql\nSELECT 1;\n",
        "s = 'a' \\\n% b\n",
    ];
    // A magic line too long to highlight is still no Python: its `"""`
    // opens no string.
    let long_magic = format!("%env VALUE={}\"\"\"\nprint(42)\n", "a".repeat(20_001));
    let cells: Vec<&str> = cells.into_iter().chain([long_magic.as_str()]).collect();
    let nb = serde_json::json!({
        "cells": cells.iter().map(|c| serde_json::json!(
            {"cell_type": "code", "metadata": {}, "outputs": [], "execution_count": 1, "source": c})).collect::<Vec<_>>(),
        "metadata": {"language_info": {"name": "python"}}, "nbformat": 4, "nbformat_minor": 5,
    });
    let html = render_notebook(&nb.to_string(), &Options::default()).unwrap();
    assert!(html.contains(r#"<span class="k">%matplotlib</span> inline"#));
    assert!(html.contains(r#"<span class="k">!</span><span class="f">pip</span>"#), "shell line as bash");
    assert!(html.contains(r#"files = <span class="k">!</span>"#));
    assert!(html.contains("\n%not_magic\n"), "a % inside a string stays string text");
    assert!(html.contains(r#"<span class="k">%%bash</span>"#));
    assert!(html.contains(r#"<span class="f">echo</span> hi"#), "cell magic body as bash");
    assert!(html.contains(r#"<span class="k">SELECT</span>"#), "writefile body by extension");
    assert!(!html.contains(r#"<span class="k">%</span>"#), "after a line continuation, % is modulo");
    assert!(html.contains(r#"<span class="f">print</span>(<span class="n">42</span>)"#), "after a long magic line");
}

/// Scripts do not run, so widgets and interactive charts get a static
/// stand-in instead of an empty box.
#[test]
fn outputs_that_need_javascript_fall_back() {
    let output = |data: serde_json::Value| serde_json::json!(
        {"output_type": "display_data", "metadata": {}, "data": data});
    let nb = serde_json::json!({
        "cells": [{"cell_type": "code", "metadata": {}, "execution_count": 1, "source": "", "outputs": [
            output(serde_json::json!({"application/vnd.plotly.v1+json": {}, "text/html": "<div id=p></div><script>Plotly.newPlot()</script>", "image/png": "iVBORw0KGgo="})),
            output(serde_json::json!({"application/vnd.vegalite.v5+json": {}, "text/plain": "alt.Chart(...)"})),
            output(serde_json::json!({"application/vnd.jupyter.widget-view+json": {}, "text/plain": "100%|##########| 10/10"})),
            output(serde_json::json!({"image/gif": "R0lGODlh"})),
        ]}],
        "metadata": {}, "nbformat": 4, "nbformat_minor": 5,
    });
    let html = render_notebook(&nb.to_string(), &Options::default()).unwrap();
    assert!(html.contains(r#"src="data:image/png;base64,iVBORw0KGgo=""#), "saved image of a plot");
    assert!(!html.contains("Plotly.newPlot"));
    assert!(html.contains(r#"class="needs-js""#), "note for a chart without an image");
    assert!(!html.contains("alt.Chart"));
    assert!(html.contains("<pre>100%|##########| 10/10</pre>"), "readable widget text");
    assert!(html.contains(r#"src="data:image/gif;base64,R0lGODlh""#));
}

/// Parts of the format the first parser dropped: output sizes (IPython's
/// retina figures), images pasted into Markdown cells, odd stream names.
#[test]
fn image_sizes_attachments_and_odd_streams() {
    let nb = serde_json::json!({
        "cells": [
            {"cell_type": "markdown", "metadata": {}, "source": "![pasted](attachment:shot.png)\n\n<img src=\"attachment:shot.png\" width=\"50\">",
             "attachments": {"shot.png": {"image/png": "iVBORw0KGgo="}}},
            {"cell_type": "code", "metadata": {}, "execution_count": 1, "source": "", "outputs": [
                {"output_type": "display_data", "data": {"image/png": "iVBORw0KGgo="},
                 "metadata": {"image/png": {"width": 400, "height": 300}}},
                {"output_type": "stream", "name": "stdlog", "text": "odd stream"},
            ]},
        ],
        "metadata": {}, "nbformat": 4, "nbformat_minor": 5,
    });
    let html = render_notebook(&nb.to_string(), &Options::default()).unwrap();
    assert!(html.contains(r#"<img alt="" src="data:image/png;base64,iVBORw0KGgo=" width="400" height="300">"#));
    assert!(html.contains(r#"<img src="data:image/png;base64,iVBORw0KGgo=" alt="pasted""#), "Markdown attachment");
    assert!(html.contains(r#"<img src="data:image/png;base64,iVBORw0KGgo=" width="50">"#), "attachment in raw HTML");
    assert!(html.contains("odd stream"));
}

#[test]
fn jpeg_frame_supplies_image_size() {
    for marker in [0xc0, 0xc2] {
        let mut jpeg = b"\xff\xd8\xff\xe0\x00\x04AB\xff".to_vec();
        jpeg.extend([marker, 0, 11, 8, 0, 12, 0, 34, 1, 1, 0x11, 0]);
        let notebook = serde_json::json!({
            "cells": [{"cell_type": "code", "source": "", "outputs": [
                {"output_type": "display_data", "data": {"image/jpeg": base64_encode(&jpeg)}}
            ]}]
        });
        let output = render_notebook(&notebook.to_string(), &Options::default()).unwrap();
        assert!(output.contains(r#"width="34" height="12">"#));
    }
}

#[test]
fn output_images_use_their_bundle_text_as_alt_text() {
    let notebook = serde_json::json!({
        "cells": [{"cell_type": "code", "source": "", "outputs": [
            {"output_type": "display_data", "data": {
                "image/png": "iVBORw0KGgo=", "text/plain": ["A plot ", "<with labels>"]
            }}
        ]}]
    });
    let output = render_notebook(&notebook.to_string(), &Options::default()).unwrap();
    assert!(output.contains(r#"<img alt="A plot &lt;with labels&gt;""#));
}

#[test]
fn long_stream_outputs_show_a_note_and_keep_later_outputs() {
    for long in ["line\n".repeat(1_000), "é".repeat(65_536)] {
        let notebook = serde_json::json!({
            "cells": [{"cell_type": "code", "source": "", "outputs": [
                {"output_type": "stream", "name": "stdout", "text": "start\n"},
                {"output_type": "stream", "name": "stdout", "text": long + "omitted"},
                {"output_type": "stream", "name": "stderr", "text": "later error"}
            ]}]
        });
        let output = render_notebook(&notebook.to_string(), &Options::default()).unwrap();
        assert!(output.contains("<pre>start\n"));
        assert!(!output.contains("omitted"));
        assert_eq!(output.matches("Some stream output was cut.").count(), 1);
        assert!(output.contains("<pre>later error</pre>"));
    }
}

#[test]
fn ipython_help_lines_keep_their_question_marks() {
    let notebook = serde_json::json!({
        "cells": [{"cell_type": "code", "source": "?obj\nobj?\npkg.obj??\nprint(1)"}]
    });
    let output = render_notebook(&notebook.to_string(), &Options::default()).unwrap();
    assert!(output.contains(r#"<span class="k">?</span>obj"#));
    assert!(output.contains(r#"obj<span class="k">?</span>"#));
    assert!(output.contains(r#"pkg.obj<span class="k">??</span>"#));
    assert!(output.contains(r#"<span class="f">print</span>"#));
}

/// With an image base, output images come apart as bytes and the page links
/// them lazily, with their size, instead of embedding base64.
#[test]
fn output_images_can_be_served_apart() {
    // A 3×2 PNG header is enough for the size.
    let png = [&b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"[..], &3u32.to_be_bytes(), &2u32.to_be_bytes()].concat();
    let b64 = base64_encode(&png);
    let nb = serde_json::json!({
        "cells": [{"cell_type": "code", "metadata": {}, "execution_count": 1, "source": "", "outputs": [
            {"output_type": "display_data", "metadata": {}, "data": {"image/png": b64}}]}],
        "metadata": {}, "nbformat": 4, "nbformat_minor": 5,
    });
    let opts = Options { image_base: Some("peek://local/_img/".into()), ..Default::default() };
    let rendered = nbhtml::render(&nb.to_string(), &opts).unwrap();
    assert_eq!(rendered.images.len(), 1);
    assert_eq!(rendered.images[0].data, png);
    assert!(rendered.html.contains(&format!(
        r#"<img alt="" src="peek://local/_img/{}" loading="lazy" decoding="async" width="3" height="2">"#,
        rendered.images[0].path
    )));
    assert!(!rendered.html.contains("base64"));
    // The plain call still embeds.
    assert!(render_notebook(&nb.to_string(), &opts).unwrap().contains("data:image/png;base64,"));
}

fn base64_encode(bytes: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    bytes.chunks(3).map(|c| {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        (0..4).map(|i| if i <= c.len() { A[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' }).collect::<String>()
    }).collect()
}

/// Sizes, attachments and fields come from an untrusted file.
#[test]
fn untrusted_fields_are_bounded() {
    let png = "iVBORw0KGgo=";
    let big = "A".repeat(100_000);
    let markdown = |source: String, attachments: serde_json::Value| serde_json::json!(
        {"cell_type": "markdown", "metadata": {}, "source": source, "attachments": attachments});
    let nb = serde_json::json!({
        "cells": [
            // Many references to one attachment.
            markdown("![x](attachment:big.png) ".repeat(600), serde_json::json!({"big.png": {"image/png": big}})),
            // Names that share a prefix; data that is not base64.
            markdown("<img src=\"attachment:a.png2\"> <img src=\"attachment:bad.png\">".into(), serde_json::json!({
                "a.png": {"image/png": "QQ=="}, "a.png2": {"image/png": png},
                "bad.png": {"image/png": "AAAA\" onerror=\"alert(1)"}})),
            markdown("null attachments".into(), serde_json::Value::Null),
            {"cell_type": "code", "metadata": {}, "execution_count": 1, "source": "", "outputs": [
                {"output_type": "display_data", "data": {"image/png": png},
                 "metadata": {"image/png": {"width": 1e30, "height": 18446744073709551615u64}}},
                {"output_type": "display_data", "data": {"text/plain": "null metadata"}, "metadata": null},
            ]},
        ],
        "metadata": {}, "nbformat": 4, "nbformat_minor": 5,
    })
    .to_string();

    let html = render_notebook(&nb, &Options::default()).unwrap();
    assert!(html.len() < 40 << 20, "embedded attachment data is capped, got {} bytes", html.len());
    assert!(html.contains(&format!(r#"<img src="data:image/png;base64,{png}">"#)), "a.png2, not a.png");
    assert!(!html.contains("onerror"));
    assert!(html.contains("null attachments") && html.contains("null metadata"));
    assert!(html.contains(r#"width="16384" height="16384""#), "sizes clamped");

    let opts = Options { image_base: Some("peek://local/_img/".into()), ..Default::default() };
    let rendered = nbhtml::render(&nb, &opts).unwrap();
    let big_bytes = 75_000; // 100 000 base64 characters
    assert_eq!(rendered.images.iter().filter(|i| i.data.len() == big_bytes).count(), 1, "stored once");
}

#[test]
fn invalid_json_is_an_error() {
    assert!(render_notebook("{ not json", &Options::default()).is_err());
}
