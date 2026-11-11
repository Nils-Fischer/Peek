use pulldown_cmark::{CodeBlockKind, CowStr, Event, Options, Parser, Tag, TagEnd, html};

use crate::{escape, highlight, may_have_tex};

/// GitHub-flavoured markdown to HTML. Math becomes `\( \)` / `\[ \]` text
/// for KaTeX; fenced code is highlighted. Raw HTML passes through (the CSP
/// blocks scripts in it). Sets `math` when the result may hold TeX.
pub fn to_html(src: &str, math: &mut bool) -> String {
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

    for ev in Parser::new_ext(src, opts) {
        match ev {
            Event::Start(Tag::CodeBlock(kind)) => {
                let lang = match kind {
                    CodeBlockKind::Fenced(info) => {
                        info.split_whitespace().next().unwrap_or("").to_string()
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
