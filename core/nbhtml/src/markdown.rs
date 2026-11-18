use pulldown_cmark::{CodeBlockKind, CowStr, Event, Options, Parser, Tag, TagEnd, html};

use crate::{escape, highlight, may_have_tex};

/// GitHub-flavoured markdown to HTML. Math becomes `\( \)` / `\[ \]` text
/// for KaTeX; fenced code is highlighted. Raw HTML passes through (the CSP
/// blocks scripts in it). Sets `math` when the result may hold TeX.
/// Without `remote_images`, web images become their alt text.
/// `attachment`: URL for the cell's pasted image `attachment:<name>`.
pub fn to_html(
    src: &str, math: &mut bool, remote_images: bool, attachment: &mut dyn FnMut(&str) -> Option<String>,
    chunks: bool,
) -> String {
    // `$…$` math is found below. Raw HTML and bare `\begin{align}` pass
    // through for peek.js, so check the source for its delimiters too.
    *math |= may_have_tex(src);
    let opts = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_MATH
        | Options::ENABLE_GFM;

    let mut events = Vec::new();
    let mut code: Option<(String, String)> = None; // (lang, text)
    let mut blocked: Option<(String, String)> = None; // (url, alt)

    for ev in Parser::new_ext(src, opts) {
        match ev {
            Event::Start(Tag::Image { link_type, dest_url, title, id }) if dest_url.starts_with(ATTACHMENT) => {
                let dest_url = attachment(&dest_url[ATTACHMENT.len()..]).map_or(dest_url, CowStr::from);
                events.push(Event::Start(Tag::Image { link_type, dest_url, title, id }));
            }
            // Raw HTML such as `<img src="attachment:a.png" width=300>`.
            Event::Html(html) | Event::InlineHtml(html) if html.contains(ATTACHMENT) => {
                events.push(Event::Html(CowStr::from(link_attachments(&html, attachment))));
            }
            Event::Start(Tag::Image { dest_url, .. }) if !remote_images && is_remote(&dest_url) => {
                blocked = Some((dest_url.to_string(), String::new()));
            }
            Event::Text(t) | Event::Code(t) if blocked.is_some() => {
                if let Some((_, alt)) = blocked.as_mut() {
                    alt.push_str(&t);
                }
            }
            Event::End(TagEnd::Image) if blocked.is_some() => {
                if let Some((url, alt)) = blocked.take() {
                    let label = if alt.trim().is_empty() { "Image" } else { alt.trim() };
                    events.push(Event::InlineHtml(CowStr::from(format!(
                        r#"<span class="img-blocked" title="{}">{}</span>"#,
                        escape(&url),
                        escape(label)
                    ))));
                }
            }
            _ if blocked.is_some() => {}
            Event::Start(Tag::CodeBlock(kind)) => {
                let lang = match kind {
                    CodeBlockKind::Fenced(info) => {
                        info.trim().to_string() // highlight::syntax_token parses it
                    }
                    CodeBlockKind::Indented => String::new(),
                };
                code = Some((lang, String::new()));
            }
            Event::Text(t) if code.is_some() => {
                if let Some((_, buf)) = code.as_mut() {
                    buf.push_str(&t);
                }
            }
            Event::End(TagEnd::CodeBlock) => {
                if let Some((lang, text)) = code.take() {
                    let html = if lang.starts_with("{code-cell}") || (chunks && is_chunk(&lang)) {
                        let height = text.lines().count() * 18 + 20;
                        let mut cell = format!(r#"<div class="cell code" style="contain-intrinsic-size:auto {height}px">"#);
                        crate::code_input(&mut cell, &text, &lang, None);
                        cell.push_str("</div>\n");
                        cell
                    } else {
                        highlight::code_block(&text, &lang)
                    };
                    events.push(Event::Html(CowStr::from(html)));
                }
            }
            Event::InlineMath(m) => {
                *math = true;
                events.push(Event::InlineHtml(CowStr::from(format!(
                r#"<span class="math">\({}\)</span>"#,
                escape(&m)
            ))))
            }
            Event::DisplayMath(m) => {
                *math = true;
                events.push(Event::InlineHtml(CowStr::from(format!(
                r#"<span class="math display">\[{}\]</span>"#,
                escape(&m)
            ))))
            }
            other => events.push(other),
        }
    }

    let mut out = String::with_capacity(src.len() * 2);
    html::push_html(&mut out, events.into_iter());
    out
}

fn is_chunk(info: &str) -> bool {
    info.starts_with('{') && info.ends_with('}')
        && info.as_bytes().get(1).is_some_and(u8::is_ascii_alphabetic)
}

/// Front matter at the start of a Markdown file (Jekyll, Quarto, R
/// Markdown, MDX): YAML between `---` lines or TOML between `+++` lines.
/// Returns the grammar token, the front matter with its delimiters, and the
/// rest of the file.
pub fn front_matter(src: &str) -> Option<(&'static str, &str, &str)> {
    let (lang, fence) = match src.get(..3)? {
        "---" => ("yaml", "---"),
        "+++" => ("toml", "+++"),
        _ => return None,
    };
    let first = src.find('\n')?;
    if src[..first].trim_end() != fence {
        return None;
    }
    let mut pos = first + 1;
    for line in src[pos..].split_inclusive('\n') {
        pos += line.len();
        let line = line.trim_end();
        if line == fence || (lang == "yaml" && line == "...") {
            return Some((lang, &src[..pos], &src[pos..]));
        }
    }
    None
}

fn is_remote(url: &str) -> bool {
    let lower = url.trim_start().to_ascii_lowercase();
    lower.starts_with("http:") || lower.starts_with("https:") || lower.starts_with("//")
}

const ATTACHMENT: &str = "attachment:";

/// Replace each `attachment:<name>` in raw HTML with its URL. The name ends
/// at a quote, space, `>` or `)`, so `a.png` never matches `a.png2`.
fn link_attachments(html: &str, attachment: &mut dyn FnMut(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find(ATTACHMENT) {
        out.push_str(&rest[..at]);
        let after = &rest[at + ATTACHMENT.len()..];
        let end = after.find(|c: char| matches!(c, '"' | '\'' | '>' | ')') || c.is_whitespace()).unwrap_or(after.len());
        let name = &after[..end];
        match attachment(name) {
            Some(url) => out.push_str(&escape(&url)),
            None => {
                out.push_str(ATTACHMENT);
                out.push_str(name);
            }
        }
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}
