use pulldown_cmark::{CodeBlockKind, CowStr, Event, Options, Parser, Tag, TagEnd, html};

use std::collections::HashMap;

use crate::ipynb::MimeBundle;
use crate::{escape, highlight, image_data_uri, may_have_tex};

/// GitHub-flavoured markdown to HTML. Math becomes `\( \)` / `\[ \]` text
/// for KaTeX; fenced code is highlighted. Raw HTML passes through (the CSP
/// blocks scripts in it). Sets `math` when the result may hold TeX.
/// Without `remote_images`, web images become their alt text.
/// `attachments`: the cell's pasted images, linked as `attachment:<name>`.
pub fn to_html(
    src: &str, math: &mut bool, remote_images: bool, attachments: &HashMap<String, MimeBundle>,
) -> String {
    // `attachment:<name>` → its image as a `data:` URI.
    let attached = |url: &str| {
        let bundle = attachments.get(url.strip_prefix("attachment:")?)?;
        image_data_uri(bundle).map(|(_, uri)| uri)
    };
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
            Event::Start(Tag::Image { link_type, dest_url, title, id }) if attached(&dest_url).is_some() => {
                let dest_url = CowStr::from(attached(&dest_url).unwrap_or_default());
                events.push(Event::Start(Tag::Image { link_type, dest_url, title, id }));
            }
            // Raw HTML such as `<img src="attachment:a.png" width=300>`.
            Event::Html(html) | Event::InlineHtml(html)
                if !attachments.is_empty() && html.contains("attachment:") =>
            {
                let mut html = html.to_string();
                for name in attachments.keys() {
                    let link = format!("attachment:{name}");
                    if let Some(uri) = html.contains(&link).then(|| attached(&link)).flatten() {
                        html = html.replace(&link, &uri);
                    }
                }
                events.push(Event::Html(CowStr::from(html)));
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
                    events.push(Event::Html(CowStr::from(highlight::code_block(&text, &lang))));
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

fn is_remote(url: &str) -> bool {
    let lower = url.trim_start().to_ascii_lowercase();
    lower.starts_with("http:") || lower.starts_with("https:") || lower.starts_with("//")
}
