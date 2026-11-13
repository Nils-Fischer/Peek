//! Code highlighting with syntect. Output is flat: each run of text gets at
//! most one `<span>` with a one-letter class (see the `.hl` rules in
//! `notebook.css`). syntect's own HTML generator nests one span per scope,
//! which made the code markup about 20 times larger than the code.

use std::sync::LazyLock;

use rayon::prelude::*;
use syntect::parsing::{ParseState, Scope, ScopeStack, SyntaxReference, SyntaxSet};
use syntect::util::LinesWithEndings;

use crate::{escape, escape_into};

/// syntect's own set (75 languages). Its grammars for Python, R and others
/// are about twice as fast as bat's newer ones, so it is asked first.
static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(SyntaxSet::load_defaults_newlines);
/// bat's set via two-face (about 220 languages: Julia, TypeScript, TOML, …),
/// loaded only for languages the first set lacks.
static EXTRA: LazyLock<SyntaxSet> = LazyLock::new(two_face::syntax::extra_newlines);

/// Scope prefix → class. "" means plain text. Like a theme: the deepest
/// scope that matches a rule wins; on that scope, the longest prefix wins.
const RULES: &[(&str, &str)] = &[
    ("comment", "c"),
    ("string", "s"),
    ("constant", "n"),
    ("entity.other.attribute-name", "n"),
    ("keyword", "k"),
    ("storage", "k"),
    ("keyword.operator", ""),
    ("keyword.operator.logical", "k"),
    ("keyword.operator.word", "k"),
    ("keyword.operator.module", "k"), // JavaScript `import`, `from`
    ("entity.name.function", "f"),
    ("variable.function", "f"),
    ("support.function", "f"),
    ("entity.name.class", "t"),
    ("entity.name.type", "t"),
    ("entity.other.inherited-class", "t"),
    ("support.type", "t"),
    ("support.class", "t"),
    ("variable.parameter", "v"),
    ("variable.language", "v"),
    ("entity.name.tag", "g"),
    ("entity.name.table", "t"), // TOML `[table]`
    ("markup.heading", "h"),
    ("meta.diff.header", "h"),
    ("meta.diff.range", "f"),
    ("meta.toc-list.line-number.diff", "f"),
    ("markup.inserted", "i"),
    ("markup.deleted", "d"),
    ("invalid", ""),
];

static SCOPES: LazyLock<Vec<(Scope, &str)>> = LazyLock::new(|| {
    RULES.iter().map(|&(s, class)| (Scope::new(s).expect("valid scope"), class)).collect()
});

fn class_of(stack: &ScopeStack) -> &'static str {
    for scope in stack.as_slice().iter().rev() {
        let best = SCOPES
            .iter()
            .filter(|(prefix, _)| prefix.is_prefix_of(*scope))
            .max_by_key(|(prefix, _)| prefix.len());
        if let Some(&(_, class)) = best {
            return class;
        }
    }
    ""
}

/// Big cells are split into chunks of about this many bytes, so that one
/// long cell does not keep the other threads waiting.
const CHUNK: usize = 4096;

/// Parser state at a chunk boundary.
type State = (ParseState, ScopeStack);

/// Highlighted `<pre>` block. Unknown languages fall back to plain text.
pub fn code_block(code: &str, lang: &str) -> String {
    let token = syntax_token(lang);
    let found = token.as_deref().and_then(|t| {
        let pick = |ss: &'static SyntaxSet| ss.find_syntax_by_token(t).map(|s| (s, ss));
        pick(&SYNTAXES).or_else(|| pick(&EXTRA))
    });
    let body = match found {
        // IPython: Jupyter's Python cells are IPython, with magics.
        Some((syntax, ss)) if syntax.name == "Python" => ipython(code, syntax, ss),
        Some((syntax, ss)) => highlight(code, syntax, ss, false),
        None => None,
    };
    pre(body, code)
}

/// Longest line that is highlighted, in bytes. Minified files are one long
/// line, which no chunk boundary splits: 1 MB of minified JavaScript takes
/// about 4 s. Editors stop at a similar limit (VS Code: 20,000).
const LONG_LINE: usize = 20_000;

/// A whole file as a highlighted `<pre>`. The grammar comes from the file
/// extension, then the whole name (`Makefile`), then the first line
/// (`#!/bin/sh`). Unknown files, and files with a very long line, are plain
/// text.
pub fn file_block(code: &str, name: &str) -> String {
    if code.split('\n').any(|line| line.len() > LONG_LINE) {
        return pre(None, code);
    }
    let ext = name.rsplit_once('.').map_or(name, |(_, e)| e).to_ascii_lowercase();
    // Extensions without a grammar of their own: the closest one.
    let ext = match ext.as_str() {
        "geojson" | "jsonc" | "json5" => "json",
        "csh" | "tcsh" | "ksh" => "bash",
        "astro" => "html",
        "vb" | "vbs" => "asa", // ASP's grammar is VBScript
        "containerfile" => "dockerfile",
        _ => &ext,
    };
    let first = code.lines().next().unwrap_or("");
    type Find<'a> = &'a dyn Fn(&'static SyntaxSet) -> Option<&'static SyntaxReference>;
    let in_sets = |find: Find| [&*SYNTAXES, &*EXTRA].into_iter().find_map(|ss| find(ss).map(|s| (s, ss)));
    let found = preferred(ext, name)
        .and_then(|grammar| in_sets(&|ss| ss.find_syntax_by_name(grammar)))
        .or_else(|| in_sets(&|ss| ss.find_syntax_by_extension(ext)))
        .or_else(|| in_sets(&|ss| ss.find_syntax_by_extension(name)))
        .or_else(|| in_sets(&|ss| ss.find_syntax_by_first_line(first)));
    pre(found.and_then(|(syntax, ss)| highlight(code, syntax, ss, false)), code)
}

/// Grammar names for files that the extension search gets wrong. For an
/// extension that several grammars claim, syntect picks the last one: `.h`
/// is Objective-C. Some extensions belong to a different language in the
/// first set (`.s`: R, `.sass`: Haml, `.fish`: bash) than in the second.
fn preferred(ext: &str, name: &str) -> Option<&'static str> {
    match name.to_ascii_lowercase().as_str() {
        "httpd.conf" | "apache.conf" | "apache2.conf" => return Some("Apache Conf"),
        _ => {}
    }
    Some(match ext {
        "h" => "C++", // also highlights C; C does not highlight C++ classes
        "s" => "ARM Assembly",
        "sass" => "Sass",
        "fish" => "Fish",
        _ => return None,
    })
}

fn pre(body: Option<String>, code: &str) -> String {
    let body = body.unwrap_or_else(|| escape(code));
    format!(r#"<pre class="hl"><code>{body}</code></pre>"#)
}

/// Python with IPython magics. A cell magic on the first line (`%%bash`,
/// `%%html`, `%%writefile x.sql`, …) sets the language of the rest of the
/// cell. Line magics and `!` shell lines are handled in `run_into`.
fn ipython(code: &str, python: &SyntaxReference, ss: &SyntaxSet) -> Option<String> {
    let Some(rest) = code.strip_prefix("%%") else {
        return highlight(code, python, ss, true);
    };
    let (header, body) = rest.split_once('\n').unwrap_or((rest, ""));
    let (name, args) = header.split_once(char::is_whitespace).unwrap_or((header, ""));
    let first_arg = args.split_whitespace().next().unwrap_or("");
    let token = match name {
        "bash" | "sh" | "system" => "bash",
        "script" => first_arg,
        "html" | "HTML" => "html",
        "javascript" | "js" => "js",
        "sql" => "sql",
        "latex" => "latex",
        "markdown" => "markdown",
        "svg" => "xml",
        "R" => "r",
        "ruby" => "ruby",
        "perl" => "perl",
        // The file's extension names the language.
        "writefile" | "file" => first_arg.rsplit('.').next().unwrap_or(""),
        // %%time, %%timeit, %%capture, … run Python.
        _ => "python",
    };
    let mut out = String::with_capacity(code.len() * 2);
    out.push_str(r#"<span class="k">%%"#);
    escape_into(&mut out, name);
    out.push_str("</span>");
    escape_into(&mut out, &header[name.len()..]);
    if body.is_empty() && !code.ends_with('\n') {
        return Some(out);
    }
    out.push('\n');
    let found = (token != "python")
        .then(|| syntax_token(token))
        .flatten()
        .and_then(|t| {
            let pick = |ss: &'static SyntaxSet| ss.find_syntax_by_token(&t).map(|s| (s, ss));
            pick(&SYNTAXES).or_else(|| pick(&EXTRA))
        });
    let body_html = match found {
        Some((syntax, ss)) => highlight(body, syntax, ss, false),
        None if token == "python" => highlight(body, python, ss, true),
        None => Some(escape(body)),
    };
    out.push_str(&body_html?);
    Some(out)
}

/// Syntax token for a kernel language or a fence info string, such as
/// `python`, `ipython3`, `console` or `{r, echo=FALSE}`. `None`: plain text.
fn syntax_token(lang: &str) -> Option<String> {
    let lang = lang.trim();
    // MyST: "{code-cell} ipython3".
    let lang = lang.strip_prefix("{code-cell}").unwrap_or(lang).trim();
    let lang = lang.trim_matches(|c| c == '{' || c == '}' || c == '.');
    let lang = lang.split([',', ' ', '{', '}']).next()?.to_ascii_lowercase();
    let token = match lang.as_str() {
        "" | "text" | "plain" | "plaintext" => return None,
        l if l.starts_with("ipython") || l == "python3" || l == "py3" || l == "pycon" => "python",
        l if l.starts_with("c++") => "c++",
        "shell" | "console" | "shell-session" | "terminal" | "bash-session" => "bash",
        "octave" => "matlab",
        "fsharp" | "f#" => "fs",
        "dockerfile" => "Dockerfile",
        l => l,
    };
    Some(token.to_string())
}

/// Each chunk after the first starts from `top_level`: the state after a
/// blank line. If the chunk before it did not end in that state (for
/// example, inside a string that spans a blank line), it is done again from
/// the real state, so the result is the same as one serial pass.
///
/// `ParseState` cannot move between threads, so each thread makes its own
/// start state and reports only whether its chunk ended at top level.
fn highlight(code: &str, syntax: &SyntaxReference, ss: &SyntaxSet, ipython: bool) -> Option<String> {
    let new = || (ParseState::new(syntax), ScopeStack::new());
    let top_level = || {
        let mut state = new();
        run_into(&mut String::new(), "\n", &mut state, ss, false).map(|_| state)
    };
    let run = |code: &str, state: State| run(code, state, ss, ipython);
    let chunks = split(code);
    if chunks.len() == 1 {
        return run(code, new()).map(|(html, _)| html);
    }

    let parallel: Vec<Option<(String, bool)>> = chunks
        .par_iter()
        .enumerate()
        .map(|(i, chunk)| {
            let start = if i == 0 { new() } else { top_level()? };
            let (html, end) = run(chunk, start)?;
            Some((html, end == top_level()?))
        })
        .collect();

    let top = top_level()?;
    let mut out = String::with_capacity(code.len() * 2);
    // Real end state of the previous chunk, when it is not `top`.
    let mut carry: Option<State> = None;
    let last = chunks.len() - 1;
    for (i, (chunk, done)) in chunks.iter().zip(parallel).enumerate() {
        let (html, ends_top) = done?;
        if let Some(start) = carry.take() {
            let (html, end) = run(chunk, start)?;
            out.push_str(&html);
            carry = (end != top).then_some(end);
        } else {
            out.push_str(&html);
            // The real end state matters only to a following chunk.
            if !ends_top && i < last {
                let start = if i == 0 { new() } else { top.clone() };
                carry = Some(run(chunk, start)?.1);
            }
        }
    }
    Some(out)
}

/// Cut before a non-indented line that follows a blank line, once a chunk
/// has at least `CHUNK` bytes.
fn split(code: &str) -> Vec<&str> {
    if code.len() < 2 * CHUNK {
        return vec![code];
    }
    let mut chunks = Vec::new();
    let (mut start, mut pos, mut prev_blank) = (0, 0, false);
    for line in LinesWithEndings::from(code) {
        let top_level = !line.starts_with(char::is_whitespace);
        if pos - start >= CHUNK && prev_blank && top_level {
            chunks.push(&code[start..pos]);
            start = pos;
        }
        prev_blank = line.trim().is_empty();
        pos += line.len();
    }
    chunks.push(&code[start..]);
    chunks
}

fn run(code: &str, mut state: State, ss: &SyntaxSet, ipython: bool) -> Option<(String, State)> {
    let mut out = String::with_capacity(code.len() * 2);
    run_into(&mut out, code, &mut state, ss, ipython)?;
    Some((out, state))
}

/// `ipython`: treat `%magic` and `!shell` lines as IPython does, but only at
/// top level, so a `%` inside a multi-line string stays part of the string.
fn run_into(
    out: &mut String, code: &str, (parse, stack): &mut State, ss: &SyntaxSet, ipython: bool,
) -> Option<()> {
    let mut spans = Spans { out, open: "" };
    let mut class = class_of(stack);
    // After a `\` line continuation, a leading `%` is the modulo operator.
    let mut continued = false;
    for line in LinesWithEndings::from(code) {
        let continues = line.trim_end().ends_with('\\');
        if ipython && !continued && stack.len() <= 1 && magic_line(&mut spans, line, ss) {
            continued = continues;
            // The Python parser sees an empty line instead, so its state
            // stays right for the lines after.
            for (_, op) in parse.parse_line("\n", ss).ok()? {
                stack.apply(&op).ok()?;
            }
            class = class_of(stack);
            continue;
        }
        continued = continues;
        let mut pos = 0;
        for (at, op) in parse.parse_line(line, ss).ok()? {
            if at > pos {
                spans.push(&line[pos..at], class);
                pos = at;
            }
            stack.apply(&op).ok()?;
            class = class_of(stack);
        }
        spans.push(&line[pos..], class);
    }
    spans.close();
    Some(())
}

/// Writes an IPython line magic (`%matplotlib inline`, `x = %timeit f()`) or
/// shell line (`!pip install x`, `files = !ls`). False if `line` is neither.
fn magic_line(spans: &mut Spans, line: &str, ss: &SyntaxSet) -> bool {
    let body = line.trim_start();
    let indent = &line[..line.len() - body.len()];
    // Optional assignment: `name =` or `a, b =`, but not `==`.
    let (target, command) = match body.split_once('=') {
        Some((lhs, rhs))
            if !lhs.trim().is_empty()
                && lhs.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | ',' | ' '))
                && !rhs.starts_with('=')
                && rhs.trim_start().starts_with(['!', '%']) =>
        {
            let rhs_start = rhs.len() - rhs.trim_start().len();
            (&body[..lhs.len() + 1 + rhs_start], rhs.trim_start())
        }
        _ => ("", body),
    };
    if !command.starts_with(['!', '%']) {
        return false;
    }
    spans.push(indent, "");
    spans.push(target, "");
    let one_line = |code: &str, token: &str| {
        let syntax = ss.find_syntax_by_token(token)?;
        run(code, (ParseState::new(syntax), ScopeStack::new()), ss, false).map(|(html, _)| html)
    };
    let (sigil_end, args_lang) = if let Some(rest) = command.strip_prefix('!') {
        (command.len() - rest.trim_start_matches('!').len(), Some("bash"))
    } else {
        let name_end = command[1..].find(|c: char| c.is_whitespace()).map_or(command.len(), |i| i + 1);
        let lang = matches!(&command[1..name_end], "time" | "timeit" | "prun").then_some("python");
        (name_end, lang)
    };
    spans.push(&command[..sigil_end], "k");
    let args = &command[sigil_end..];
    match args_lang.and_then(|lang| one_line(args, lang)) {
        Some(html) => spans.raw(&html),
        None => spans.push(args, ""),
    }
    true
}

/// Writes text runs; neighbours with the same class share one span.
struct Spans<'a> {
    out: &'a mut String,
    open: &'static str,
}

impl Spans<'_> {
    fn push(&mut self, text: &str, class: &'static str) {
        if text.is_empty() {
            return;
        }
        if class != self.open {
            self.close();
            if !class.is_empty() {
                self.out.push_str(r#"<span class=""#);
                self.out.push_str(class);
                self.out.push_str(r#"">"#);
            }
            self.open = class;
        }
        escape_into(self.out, text);
    }

    /// Already highlighted HTML.
    fn raw(&mut self, html: &str) {
        self.close();
        self.out.push_str(html);
    }

    fn close(&mut self) {
        if !self.open.is_empty() {
            self.out.push_str("</span>");
        }
        self.open = "";
    }
}
