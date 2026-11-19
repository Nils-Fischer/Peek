//! Code highlighting with syntect. Output is flat: each run of text gets at
//! most one `<span>` with a one-letter class (see the `.hl` rules in
//! `notebook.css`). syntect's own HTML generator nests one span per scope,
//! which made the code markup about 20 times larger than the code.
//!
//! Text is highlighted in blocks, in order ([`Engine`]), so that a large file
//! can show its start before the rest is done. The colours are the same as
//! one serial pass: the parse state carries over from block to block.

use std::collections::VecDeque;
use std::ops::Range;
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

static SCOPES: LazyLock<Vec<(Scope, &str)>> =
    LazyLock::new(|| RULES.iter().map(|&(s, class)| (Scope::new(s).expect("valid scope"), class)).collect());

fn class_of(stack: &ScopeStack) -> &'static str {
    for scope in stack.as_slice().iter().rev() {
        let best =
            SCOPES.iter().filter(|(prefix, _)| prefix.is_prefix_of(*scope)).max_by_key(|(prefix, _)| prefix.len());
        if let Some(&(_, class)) = best {
            return class;
        }
    }
    ""
}

/// Longest line that is highlighted, in bytes. Minified files are one long
/// line, which no block boundary splits: 1 MB of minified JavaScript takes
/// about 4 s. Editors stop at a similar limit (VS Code: 20,000). A longer
/// line is plain text; the lines around it keep their colours.
pub(crate) const LONG_LINE: usize = 20_000;

/// The first block: the first screens, highlighted at once. At most this
/// many lines and bytes, so that its time does not grow with the file.
const FIRST_LINES: usize = 120;
const FIRST: usize = 16 << 10;
/// Later blocks of a file. Each is one part of the page.
const CHUNK: usize = 32 << 10;
/// Blocks per wave, per thread. Several, so that threads that finish early
/// (or run on efficiency cores) take more of them.
const WAVE: usize = 4;
/// Blocks of a notebook cell or Markdown code block. Small, so that one
/// long cell does not keep the other threads waiting.
const CELL_CHUNK: usize = 8 << 10;
/// Lines between two marks (see `run`).
const MARK: usize = 16;
/// Bytes of a file that are highlighted; the rest is plain text. In WebKit,
/// highlighted code takes about 60 MB of memory per MB (a span and a text
/// node per token), plain text about 3 MB.
const COLOURS: usize = 4 << 20;
/// Longest line that the parser goes over without colouring it (see
/// `Engine::parse_long`). The parser takes about 1.5 s per MB of minified
/// JavaScript, so this delays the parts after such a line by up to 0.4 s.
const LONG_PARSE: usize = 256 << 10;
/// Characters per row of wrapped long-line text, for its estimated height.
const WRAP: usize = 110;

/// Highlighted `<pre>` block. Unknown languages fall back to plain text.
pub fn code_block(code: &str, lang: &str) -> String {
    let grammar = syntax_token(lang).and_then(|t| by_token(&t));
    let body = match grammar {
        // IPython: Jupyter's Python cells are IPython, with magics.
        Some(g) if g.syntax.name == "Python" => ipython(code, g),
        Some(g) => highlight(code, g),
        None => escape(code),
    };
    format!(r#"<pre class="hl"><code>{body}</code></pre>"#)
}

/// A whole file, highlighted in blocks. The grammar comes from the file
/// extension, then the whole name (`Makefile`), then the first line
/// (`#!/bin/sh`). Unknown files are plain text.
pub(crate) fn file_stream(text: String, name: &str) -> Stream {
    let ansi = name.rsplit_once('.').is_some_and(|(_, ext)| {
        (ext.eq_ignore_ascii_case("log") || ext.eq_ignore_ascii_case("txt")) && text.contains("\x1b[")
    });
    // A `\r` writes over the text before it on the same line, which may be
    // in an earlier block: apply them to the whole text first.
    let text = match ansi.then(|| crate::ansi::apply_carriage_returns(&text)) {
        Some(std::borrow::Cow::Owned(applied)) => applied,
        _ => text,
    };
    let grammar = if ansi { None } else { file_grammar(&text, name) };
    let mut engine = Engine::new(grammar, FIRST, CHUNK, COLOURS);
    engine.ansi = ansi.then(crate::ansi::Renderer::default);
    Stream { text, engine }
}

fn file_grammar(code: &str, name: &str) -> Option<Grammar> {
    type Find<'a> = &'a dyn Fn(&'static SyntaxSet) -> Option<&'static SyntaxReference>;
    let ext = name.rsplit_once('.').map_or(name, |(_, e)| e).to_ascii_lowercase();
    // Extensions without a grammar of their own: the closest one.
    let ext = match ext.as_str() {
        "geojson" | "jsonc" | "json5" => "json",
        "plist" => "xml",
        "csh" | "tcsh" | "ksh" => "bash",
        "astro" => "html",
        "vb" | "vbs" => "asa", // ASP's grammar is VBScript
        "containerfile" => "dockerfile",
        // Lock files of many tools. The grammars name some (`Cargo.lock`,
        // `uv.lock`, `Pipfile.lock`); the others by their format.
        "lock" => match name.to_ascii_lowercase().as_str() {
            "yarn.lock" | "podfile.lock" | "pubspec.lock" => "yaml",
            "bun.lock" | "composer.lock" | "flake.lock" | "deno.lock" => "json",
            _ if code.trim_start().starts_with('{') => "json",
            _ => &ext,
        },
        _ => &ext,
    };
    // A first line up to LONG_LINE is matched whole: some patterns need its
    // end (HTTP's `GET / HTTP/1.1`). A longer line is cut there, because
    // searching a 4 MB line takes 240 ms.
    let first = code.lines().next().unwrap_or("");
    let mut end = first.len().min(LONG_LINE);
    while !first.is_char_boundary(end) {
        end -= 1;
    }
    let first = &first[..end];
    let in_sets = |find: Find| {
        [&*SYNTAXES, &*EXTRA].into_iter().find_map(|ss| find(ss).map(|syntax| Grammar { syntax, ss, ipython: false }))
    };
    preferred(ext, name)
        .and_then(|grammar| in_sets(&|ss| ss.find_syntax_by_name(grammar)))
        .or_else(|| in_sets(&|ss| ss.find_syntax_by_extension(ext)))
        .or_else(|| in_sets(&|ss| ss.find_syntax_by_extension(name)))
        .or_else(|| in_sets(&|ss| ss.find_syntax_by_first_line(first)))
}

fn by_token(token: &str) -> Option<Grammar> {
    let pick =
        |ss: &'static SyntaxSet| ss.find_syntax_by_token(token).map(|syntax| Grammar { syntax, ss, ipython: false });
    pick(&SYNTAXES).or_else(|| pick(&EXTRA))
}

pub(crate) fn thumbnail_file(text: &str, name: &str, count: usize) -> Vec<Vec<crate::thumbnail::Run>> {
    thumbnail_lines(text, file_grammar(text, name), count)
}

pub(crate) fn thumbnail_cell(text: &str, lang: &str, count: usize) -> Vec<Vec<crate::thumbnail::Run>> {
    thumbnail_lines(text, syntax_token(lang).and_then(|token| by_token(&token)), count)
}

fn thumbnail_lines(text: &str, grammar: Option<Grammar>, count: usize) -> Vec<Vec<crate::thumbnail::Run>> {
    use crate::thumbnail::Run;

    let mut state = grammar.map(|g| State::new(g.syntax));
    text.split_inclusive('\n')
        .take(count)
        .map(|line| {
            let source = line.trim_end_matches(['\r', '\n']);
            let source = &source[..source.floor_char_boundary(512)];
            let Some((state, grammar)) = state.as_mut().zip(grammar) else {
                return vec![Run::new(source, "")];
            };
            if line.len() > LONG_LINE {
                let _ = state.skip("\n", grammar.ss);
                return vec![Run::new(source, "")];
            }
            let Ok(ops) = state.parse.parse_line(line, grammar.ss) else {
                return vec![Run::new(source, "")];
            };
            let mut runs = Vec::new();
            let mut pos = 0;
            for (end, op) in ops {
                let end = end.min(source.len());
                if end > pos {
                    Run::append(&mut runs, &source[pos..end], class_of(&state.stack));
                    pos = end;
                }
                if state.stack.apply(&op).is_err() {
                    return vec![Run::new(source, "")];
                }
            }
            Run::append(&mut runs, &source[pos..], class_of(&state.stack));
            runs
        })
        .collect()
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

/// Python with IPython magics. A cell magic on the first line (`%%bash`,
/// `%%html`, `%%writefile x.sql`, …) sets the language of the rest of the
/// cell. Line magics and `!` shell lines are handled in `run`.
fn ipython(code: &str, python: Grammar) -> String {
    let python = Grammar { ipython: true, ..python };
    let Some(rest) = code.strip_prefix("%%") else {
        return highlight(code, python);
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
        return out;
    }
    out.push('\n');
    let found = (token != "python").then(|| syntax_token(token)).flatten().and_then(|t| by_token(&t));
    let body_html = match found {
        Some(g) => highlight(body, g),
        None if token == "python" => highlight(body, python),
        None => escape(body),
    };
    out.push_str(&body_html);
    out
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

/// All of `code`, highlighted. Long lines are plain text.
fn highlight(code: &str, grammar: Grammar) -> String {
    let mut engine = Engine::new(Some(grammar), CELL_CHUNK, CELL_CHUNK, usize::MAX);
    let mut out = String::with_capacity(code.len() * 2);
    while let Some(block) = engine.next(code) {
        out.push_str(&block.html);
    }
    out
}

/// A grammar and how to apply it.
#[derive(Clone, Copy)]
struct Grammar {
    syntax: &'static SyntaxReference,
    ss: &'static SyntaxSet,
    /// Jupyter's Python: `%magic` and `!shell` lines (see `run`).
    ipython: bool,
}

/// Parser state between two lines.
#[derive(Clone, PartialEq, Eq)]
struct State {
    parse: ParseState,
    stack: ScopeStack,
}

impl State {
    fn new(syntax: &SyntaxReference) -> State {
        State { parse: ParseState::new(syntax), stack: ScopeStack::new() }
    }

    /// Parse `line` and apply it to the scope stack, without output.
    fn skip(&mut self, line: &str, ss: &SyntaxSet) -> Option<()> {
        for (_, op) in self.parse.parse_line(line, ss).ok()? {
            self.stack.apply(&op).ok()?;
        }
        Some(())
    }
}

/// Moves a value to another thread. `ParseState` is not `Send` only because
/// a context with backreferences keeps an onig `Region`: two heap arrays
/// that it owns and frees itself, with no thread-local state, so moving it
/// is safe. Nothing in it is shared.
struct Sent<T>(T);
// SAFETY: see above; `State` and `Spec` own all their data.
unsafe impl Send for Sent<State> {}
// SAFETY: as above.
unsafe impl Send for Sent<Spec> {}

/// One block of highlighted HTML.
pub(crate) struct Block {
    pub html: String,
    /// Rows the block shows, for its estimated height.
    pub rows: usize,
    /// New source lines that start in this block.
    pub lines: usize,
    pub kind: Kind,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Code,
    /// Part of a line longer than `LONG_LINE`: plain text that wraps.
    Long,
    /// A note to the reader: the colours end here (`COLOURS`).
    Note,
}

/// A text that owns its [`Engine`].
pub(crate) struct Stream {
    text: String,
    engine: Engine,
}

impl Stream {
    pub(crate) fn next(&mut self) -> Option<Block> {
        self.engine.next(&self.text)
    }
}

/// Highlights a text in blocks, in order, and carries the parse state from
/// block to block.
///
/// The first block is done at once. After it, blocks come in waves, one per
/// thread and more: each block of a wave is highlighted in parallel from a
/// guess, the real state at the start of the wave. Then, in order, each
/// guess is checked against the real state at the block's start. A wrong
/// guess is done again from the real state, but only until the two runs
/// meet at a mark (every `MARK` lines); from there on the guessed run is
/// right. So the colours are the same as one serial pass.
///
/// Blocks are cut at lines that look like top level, after a blank line if
/// possible, so that most guesses are right: in a file inside one open
/// block (`namespace x {`), each such line is at the same depth.
struct Engine {
    /// `None`: plain text (no grammar, or the grammar failed).
    grammar: Option<Grammar>,
    ansi: Option<crate::ansi::Renderer>,
    /// Bytes done.
    pos: usize,
    /// Parser state at `pos`, with a grammar.
    state: Option<State>,
    first: usize,
    chunk: usize,
    /// Bytes after which the text is plain.
    colours: usize,
    /// The long line that `pos` is in, while its blocks come.
    long: Option<Range<usize>>,
    /// A long line whose text is out but that the parser has not seen.
    unparsed: Option<Range<usize>>,
    done: VecDeque<Block>,
}

/// A block highlighted from a guessed start state.
struct Spec {
    html: String,
    marks: Vec<Mark>,
    end: State,
}

/// The run at a mark: the length of its HTML so far, and its state.
struct Mark {
    html: usize,
    state: State,
}

impl Engine {
    fn new(grammar: Option<Grammar>, first: usize, chunk: usize, colours: usize) -> Engine {
        let state = grammar.map(|g| State::new(g.syntax));
        Engine {
            grammar,
            ansi: None,
            pos: 0,
            state,
            first,
            chunk,
            colours,
            long: None,
            unparsed: None,
            done: VecDeque::new(),
        }
    }

    fn plain(&mut self, text: &str, start: usize) -> String {
        match &mut self.ansi {
            Some(ansi) => ansi.render(text, start < self.colours),
            None => escape(text),
        }
    }

    fn next(&mut self, text: &str) -> Option<Block> {
        if self.done.is_empty() && self.pos < text.len() {
            self.fill(text);
        }
        self.done.pop_front()
    }

    fn fill(&mut self, text: &str) {
        // The state after a long line matters only if colours go on after it.
        if let Some(line) = self.unparsed.take()
            && line.end < self.colours
        {
            self.parse_long(text, line);
        }
        // Checked before long lines too: a run of them must not keep the
        // parser busy past the limit.
        if self.long.is_none() && self.grammar.is_some() && self.pos >= self.colours {
            (self.grammar, self.state) = (None, None);
            let mb = self.colours >> 20;
            let html =
                format!("Colours end here, after {mb} MB: more would take too much memory. The rest is plain text.");
            self.done.push_back(Block { html, rows: 2, lines: 0, kind: Kind::Note });
        }
        if self.long.is_some() || line_at(text, self.pos).len() > LONG_LINE {
            return self.long_line(text);
        }
        let (size, count) =
            if self.pos == 0 { (self.first, 1) } else { (self.chunk, WAVE * rayon::current_num_threads()) };
        let mut ranges = Vec::with_capacity(count);
        let mut at = self.pos;
        // Colours stop at the end of the line that `colours` falls in.
        let limit = if self.grammar.is_some() { line_end(text, self.colours) } else { text.len() };
        while ranges.len() < count && at < limit && line_at(text, at).len() <= LONG_LINE {
            let end = if at == 0 { first_cut(text, size) } else { cut(text, at, size) };
            let end = end.min(limit);
            ranges.push(at..end);
            at = end;
        }
        let highlighted = match (self.grammar, self.state.take()) {
            (Some(g), Some(state)) => wave(text, &ranges, g, state),
            _ => None,
        };
        let htmls = if let Some((htmls, state)) = highlighted {
            self.state = Some(state);
            htmls
        } else {
            self.grammar = None;
            ranges.iter().map(|r| self.plain(&text[r.clone()], r.start)).collect()
        };
        for (html, r) in htmls.into_iter().zip(&ranges) {
            let lines = rows(&text[r.clone()]);
            self.done.push_back(Block { html, rows: lines, lines, kind: Kind::Code });
        }
        self.pos = at;
    }

    /// One block of a line too long to highlight: plain text. One block
    /// per call, so that a huge line is not held twice (text and HTML).
    /// The parser goes over the line later (`parse_long`), so its text
    /// shows first.
    fn long_line(&mut self, text: &str) {
        let line = match &self.long {
            Some(line) => line.clone(),
            None => self.pos..self.pos + line_at(text, self.pos).len(),
        };
        let mut cut = line.end.min(self.pos + self.chunk);
        while !text.is_char_boundary(cut) {
            cut -= 1;
        }
        let piece = &text[self.pos..cut];
        let lines = usize::from(self.pos == line.start);
        let html = self.plain(piece, self.pos);
        self.done.push_back(Block { html, rows: piece.len().div_ceil(WRAP), lines, kind: Kind::Long });
        self.pos = cut;
        if cut < line.end {
            self.long = Some(line);
            return;
        }
        self.long = None;
        // With nothing after it, the state after the line is not needed.
        if line.end < text.len() {
            self.unparsed = Some(line);
        }
    }

    /// Run the parser over a long line whose text is out, so that the
    /// lines after it get the right colours (a string or comment may go on
    /// after it). A line over `LONG_PARSE` bytes counts as an empty line
    /// instead: one line cannot be split, and it may cost seconds.
    /// IPython: a magic or shell line counts as an empty line, as in `run`.
    fn parse_long(&mut self, text: &str, line: Range<usize>) {
        if let (Some(g), Some(state)) = (self.grammar, &mut self.state) {
            let magic = g.ipython
                && !after_continuation(text, line.start)
                && state.stack.len() <= 1
                && magic_parts(&text[line.clone()]).is_some();
            let source = if magic || line.len() > LONG_PARSE { "\n" } else { &text[line] };
            if state.skip(source, g.ss).is_none() {
                (self.grammar, self.state) = (None, None);
            }
        }
    }
}

/// Highlight `ranges` of `text`, which follow each other, from `state`.
/// Returns their HTML and the state at the end. See [`Engine`]. When a
/// guess is wrong and its fix never meets the guessed run, the block costs
/// a serial pass; the next blocks are still checked, as their real start
/// state may match the guess.
fn wave(text: &str, ranges: &[Range<usize>], g: Grammar, mut state: State) -> Option<(Vec<String>, State)> {
    let continued = |at: usize| g.ipython && after_continuation(text, at);
    if let [r] = ranges {
        let mut html = String::with_capacity(r.len() * 2);
        run(&mut html, &text[r.clone()], &mut state, g, continued(r.start), |_, _| true)?;
        return Some((vec![html], state));
    }
    let guess = state.clone();
    let starts: Vec<Sent<State>> = ranges.iter().map(|_| Sent(guess.clone())).collect();
    let specs: Vec<Option<Sent<Spec>>> = ranges
        .par_iter()
        .zip(starts)
        .map(|(r, Sent(start))| speculate(&text[r.clone()], start, g, continued(r.start)).map(Sent))
        .collect();
    let mut htmls = Vec::with_capacity(ranges.len());
    for (r, spec) in ranges.iter().zip(specs) {
        let Sent(spec) = spec?;
        if state == guess {
            htmls.push(spec.html);
            state = spec.end;
        } else {
            htmls.push(fix(&text[r.clone()], &mut state, spec, g, continued(r.start))?);
        }
    }
    Some((htmls, state))
}

fn speculate(code: &str, mut state: State, g: Grammar, continued: bool) -> Option<Spec> {
    let mut html = String::with_capacity(code.len() * 2);
    let mut marks = Vec::new();
    run(&mut html, code, &mut state, g, continued, |len, state| {
        marks.push(Mark { html: len, state: state.clone() });
        true
    })?;
    Some(Spec { html, marks, end: state })
}

/// `spec` started from a wrong state; `state` is the real one. Highlight
/// from `state` until both runs have the same state at a mark, then take
/// the rest from `spec`. Marks fall on the same lines in both runs.
fn fix(code: &str, state: &mut State, spec: Spec, g: Grammar, continued: bool) -> Option<String> {
    let mut html = String::with_capacity(code.len() * 2);
    let mut marks = spec.marks.iter();
    let mut met = None;
    run(&mut html, code, state, g, continued, |_, now| {
        let mark = marks.next().expect("same marks in both runs");
        if *now == mark.state {
            met = Some(mark.html);
        }
        met.is_none()
    })?;
    if let Some(at) = met {
        html.push_str(&spec.html[at..]);
        *state = spec.end;
    }
    Some(html)
}

/// Highlights `code`, whole lines, from `state` into `out`. Every `MARK`
/// lines it closes its spans and calls `mark(out.len(), state)`; it stops
/// there when `mark` returns false. `continued`: the line before `code`
/// ends in `\`.
///
/// IPython (`g.ipython`): `%magic` and `!shell` lines count only at top
/// level, so a `%` inside a multi-line string stays part of the string.
fn run(
    out: &mut String,
    code: &str,
    state: &mut State,
    g: Grammar,
    mut continued: bool,
    mut mark: impl FnMut(usize, &State) -> bool,
) -> Option<()> {
    let mut spans = Spans { out, open: "" };
    let mut class = class_of(&state.stack);
    for (n, line) in LinesWithEndings::from(code).enumerate() {
        if n > 0 && n % MARK == 0 {
            spans.close();
            if !mark(spans.out.len(), state) {
                return Some(());
            }
        }
        // After a `\` line continuation, a leading `%` is the modulo operator.
        let ends_with_backslash = line.trim_end().ends_with('\\');
        if g.ipython && !continued && state.stack.len() <= 1 && magic_line(&mut spans, line, g.ss) {
            continued = ends_with_backslash;
            // The Python parser sees an empty line instead, so its state
            // stays right for the lines after.
            state.skip("\n", g.ss)?;
            class = class_of(&state.stack);
            continue;
        }
        continued = ends_with_backslash;
        let mut pos = 0;
        for (at, op) in state.parse.parse_line(line, g.ss).ok()? {
            if at > pos {
                spans.push(&line[pos..at], class);
                pos = at;
            }
            state.stack.apply(&op).ok()?;
            class = class_of(&state.stack);
        }
        spans.push(&line[pos..], class);
    }
    spans.close();
    Some(())
}

/// The line that starts at `at`, with its line break.
fn line_at(text: &str, at: usize) -> &str {
    let rest = &text[at..];
    rest.find('\n').map_or(rest, |i| &rest[..=i])
}

/// Start of the first line at or after byte `at`.
fn line_end(text: &str, at: usize) -> usize {
    if at == 0 || at >= text.len() || text.as_bytes()[at - 1] == b'\n' {
        return at.min(text.len());
    }
    text.as_bytes()[at..].iter().position(|&b| b == b'\n').map_or(text.len(), |i| at + i + 1)
}

/// Whether the line before `at` ends in `\`.
fn after_continuation(text: &str, at: usize) -> bool {
    let before = &text[..at];
    let before = before.strip_suffix('\n').unwrap_or(before);
    before[before.rfind('\n').map_or(0, |i| i + 1)..].trim_end().ends_with('\\')
}

fn rows(text: &str) -> usize {
    text.bytes().filter(|&b| b == b'\n').count() + usize::from(!text.ends_with('\n'))
}

/// End of a block that starts at `start` (not a long line): at least
/// `size` bytes, then the next line that looks like top level (it starts
/// with neither white space nor a closing bracket), best after a blank
/// line; failing that, after `size * 1.5` bytes. Stops before a long line.
fn cut(text: &str, start: usize, size: usize) -> usize {
    let (mut pos, mut prev_blank, mut top_line) = (start, false, None);
    while pos < text.len() {
        let line = line_at(text, pos);
        if pos > start {
            if line.len() > LONG_LINE {
                return pos;
            }
            if pos - start >= size {
                let top = looks_top(line);
                if top && prev_blank {
                    return pos;
                }
                if top && top_line.is_none() {
                    top_line = Some(pos);
                }
                if pos - start >= size + size / 2 {
                    return top_line.unwrap_or(pos);
                }
            }
        }
        prev_blank = line.trim().is_empty();
        pos += line.len();
    }
    text.len()
}

/// End of the first block: the first line that looks like top level after
/// `FIRST_LINES` lines, so that the first wave guesses from a state that
/// later blocks often share; or after `size` bytes. Stops before a long
/// line.
fn first_cut(text: &str, size: usize) -> usize {
    let (mut pos, mut n) = (0, 0);
    while pos < text.len() && pos < size {
        let line = line_at(text, pos);
        if n > 0 && (line.len() > LONG_LINE || n >= FIRST_LINES && looks_top(line)) {
            break;
        }
        pos += line.len();
        n += 1;
    }
    pos
}

/// Starts with neither white space nor a closing bracket.
fn looks_top(line: &str) -> bool {
    !line.starts_with(|c: char| c.is_whitespace() || matches!(c, '}' | ')' | ']'))
}

/// Writes an IPython line magic (`%matplotlib inline`, `x = %timeit f()`) or
/// shell line (`!pip install x`, `files = !ls`), or a help line.
fn magic_line(spans: &mut Spans, line: &str, ss: &'static SyntaxSet) -> bool {
    let Some((indent, target, command)) = magic_parts(line) else {
        return false;
    };
    spans.push(indent, "");
    spans.push(target, "");
    let one_line = |code: &str, token: &str| {
        let syntax = ss.find_syntax_by_token(token)?;
        let mut html = String::new();
        let g = Grammar { syntax, ss, ipython: false };
        run(&mut html, code, &mut State::new(syntax), g, false, |_, _| true).map(|()| html)
    };
    if let Some((subject, sigil, tail)) = help_suffix(command) {
        match one_line(subject, "python") {
            Some(html) => spans.raw(&html),
            None => spans.push(subject, ""),
        }
        spans.push(sigil, "k");
        spans.push(tail, "");
        return true;
    }
    let (sigil_end, args_lang) = if let Some(rest) = command.strip_prefix('!') {
        (command.len() - rest.trim_start_matches('!').len(), Some("bash"))
    } else if let Some(rest) = command.strip_prefix('?') {
        (command.len() - rest.trim_start_matches('?').len(), Some("python"))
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

/// An IPython magic, shell, or help line, split into its indent,
/// assignment target and command.
fn magic_parts(line: &str) -> Option<(&str, &str, &str)> {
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
    (command.starts_with(['!', '%', '?']) || help_suffix(command).is_some()).then_some((indent, target, command))
}

/// An object name followed by `?` or `??` and optional white space.
fn help_suffix(command: &str) -> Option<(&str, &str, &str)> {
    let trimmed = command.trim_end();
    let subject = trimmed.strip_suffix('?')?;
    let subject = subject.strip_suffix('?').unwrap_or(subject);
    let name = subject.split('.').all(|part| {
        let mut chars = part.chars();
        chars.next().is_some_and(|c| c == '_' || c.is_alphabetic()) && chars.all(|c| c == '_' || c.is_alphanumeric())
    });
    name.then_some((subject, &trimmed[subject.len()..], &command[trimmed.len()..]))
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

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/samples");

    /// Each text byte with its class, so that HTML whose spans are cut in
    /// other places compares equal.
    fn colours(html: &str) -> Vec<(u8, u8)> {
        let (mut out, mut class, mut rest) = (Vec::new(), b' ', html.as_bytes());
        while let Some(&b) = rest.first() {
            if let Some(after) = rest.strip_prefix(b"<span class=\"") {
                class = after[0];
                rest = &after[3..];
            } else if let Some(after) = rest.strip_prefix(b"</span>") {
                class = b' ';
                rest = after;
            } else {
                out.push((b, class));
                rest = &rest[1..];
            }
        }
        out
    }

    fn serial(code: &str, g: Grammar) -> String {
        let mut html = String::new();
        run(&mut html, code, &mut State::new(g.syntax), g, false, |_, _| true).unwrap();
        html
    }

    /// Small blocks, so that a short text has many waves.
    fn in_blocks(code: &str, g: Grammar) -> String {
        let mut engine = Engine::new(Some(g), 512, 1024, usize::MAX);
        let mut html = String::new();
        while let Some(block) = engine.next(code) {
            html.push_str(&block.html);
        }
        html
    }

    fn sample(name: &str) -> String {
        std::fs::read_to_string(format!("{SAMPLES}/{name}")).unwrap()
    }

    #[test]
    fn blocks_have_the_colours_of_one_serial_pass() {
        let cpp = sample("test.cpp");
        let mut dense = String::new();
        for line in cpp.lines().filter(|line| !line.trim().is_empty()) {
            dense.push_str(line);
            dense.push('\n');
        }
        let scss = sample("example.scss");
        let py = sample("battest.py");
        let cases = [
            ("plain", "x.cpp", cpp.repeat(8)),
            ("dense", "x.cpp", dense.repeat(8)),
            ("nested", "x.cpp", format!("namespace bench {{\n{}}}\n", cpp.repeat(8))),
            ("nested", "x.scss", format!("{{\n{}}}\n", scss.repeat(8))),
            ("literal", "x.cpp", format!("{cpp}\n/*\n{}*/\n{cpp}", cpp.replace("*/", "* /").repeat(8))),
            ("literal", "x.py", format!("s = \"\"\"\n{}\"\"\"\n{py}", py.replace("\"\"\"", "'''").repeat(8))),
        ];
        for (shape, name, code) in cases {
            let g = file_grammar(&code, name).unwrap();
            assert_eq!(colours(&in_blocks(&code, g)), colours(&serial(&code, g)), "{name} {shape}");
        }
    }

    #[test]
    fn ipython_blocks_have_the_colours_of_one_serial_pass() {
        let line = "x = 1 + \\\n    %2\n%timeit f(x)\n!ls -la\ns = '''\n%not_magic\n'''\n\n";
        let code = line.repeat(200);
        let g = Grammar { ipython: true, ..by_token("python").unwrap() };
        assert_eq!(colours(&in_blocks(&code, g)), colours(&serial(&code, g)));
    }
}
