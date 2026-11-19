//! ANSI SGR escape codes (kernel tracebacks, colored stdout) to HTML spans.
//! Carriage returns overwrite the line, so progress bars show their last state.

use std::{borrow::Cow, fmt::Write};

use crate::escape;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Color {
    Basic(u8), // 0..=15, styled by CSS classes
    Rgb(u8, u8, u8),
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
struct Style {
    fg: Option<Color>,
    bg: Option<Color>,
    bold: bool,
    faint: bool,
    italic: bool,
    underline: bool,
}

impl Style {
    fn is_plain(&self) -> bool {
        *self == Style::default()
    }

    fn open_tag(&self) -> String {
        let mut classes = Vec::new();
        let mut css = String::new();
        for (color, kind) in [(self.fg, "fg"), (self.bg, "bg")] {
            match color {
                Some(Color::Basic(n)) => classes.push(format!("ansi-{kind}-{n}")),
                Some(Color::Rgb(r, g, b)) => {
                    let prop = if kind == "fg" { "color" } else { "background-color" };
                    let _ = write!(css, "{prop}:#{r:02x}{g:02x}{b:02x};");
                }
                None => {}
            }
        }
        for (on, name) in [
            (self.bold, "ansi-bold"),
            (self.faint, "ansi-faint"),
            (self.italic, "ansi-italic"),
            (self.underline, "ansi-underline"),
        ] {
            if on {
                classes.push(name.to_string());
            }
        }
        let mut tag = String::from("<span");
        if !classes.is_empty() {
            let _ = write!(tag, r#" class="{}""#, classes.join(" "));
        }
        if !css.is_empty() {
            let _ = write!(tag, r#" style="{css}""#);
        }
        tag.push('>');
        tag
    }

    fn apply(&mut self, params: &[u16]) {
        let mut i = 0;
        if params.is_empty() {
            *self = Style::default();
        }
        while i < params.len() {
            let p = params[i];
            match p {
                0 => *self = Style::default(),
                1 => self.bold = true,
                2 => self.faint = true,
                3 => self.italic = true,
                4 => self.underline = true,
                22 => (self.bold, self.faint) = (false, false),
                23 => self.italic = false,
                24 => self.underline = false,
                30..=37 => self.fg = Some(Color::Basic((p - 30) as u8)),
                39 => self.fg = None,
                40..=47 => self.bg = Some(Color::Basic((p - 40) as u8)),
                49 => self.bg = None,
                90..=97 => self.fg = Some(Color::Basic((p - 90 + 8) as u8)),
                100..=107 => self.bg = Some(Color::Basic((p - 100 + 8) as u8)),
                38 | 48 => {
                    let (color, used) = extended_color(&params[i + 1..]);
                    if let Some(c) = color {
                        if p == 38 {
                            self.fg = Some(c);
                        } else {
                            self.bg = Some(c);
                        }
                    }
                    i += used;
                }
                _ => {}
            }
            i += 1;
        }
    }
}

/// `5;n` (256-color) or `2;r;g;b` (truecolor). Returns params consumed.
/// A value over 255 makes no color.
fn extended_color(rest: &[u16]) -> (Option<Color>, usize) {
    let byte = |v: &u16| u8::try_from(*v).ok();
    match rest {
        [5, n, ..] => (byte(n).map(color_256), 2),
        [2, r, g, b, ..] => (byte(r).zip(byte(g)).zip(byte(b)).map(|((r, g), b)| Color::Rgb(r, g, b)), 4),
        _ => (None, rest.len()),
    }
}

fn color_256(n: u8) -> Color {
    match n {
        0..=15 => Color::Basic(n),
        16..=231 => {
            let n = n - 16;
            let level = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            Color::Rgb(level(n / 36), level((n / 6) % 6), level(n % 6))
        }
        _ => {
            let v = 8 + (n - 232) * 10;
            Color::Rgb(v, v, v)
        }
    }
}

pub fn to_html(input: &str) -> String {
    Renderer::default().render(input, true)
}

/// ANSI styles and escape codes can carry on in the next block.
#[derive(Default)]
pub(crate) struct Renderer {
    style: Style,
    escape: Escape,
    params: String,
}

#[derive(Default)]
enum Escape {
    #[default]
    Text,
    Start,
    Csi,
    LongCsi,
}

impl Renderer {
    pub(crate) fn render(&mut self, input: &str, colours: bool) -> String {
        let text = apply_carriage_returns(input);
        let mut out = String::with_capacity(text.len() + 64);
        let mut style = if colours { self.style } else { Style::default() };
        let mut open = false;
        let mut chunk = String::new();

        let flush = |out: &mut String, chunk: &mut String, style: &Style, open: &mut bool| {
            if chunk.is_empty() {
                return;
            }
            if !*open && !style.is_plain() {
                out.push_str(&style.open_tag());
                *open = true;
            }
            out.push_str(&escape(chunk));
            chunk.clear();
        };

        for c in text.chars() {
            match self.escape {
                Escape::Text if c == '\x1b' => self.escape = Escape::Start,
                Escape::Text => chunk.push(c),
                Escape::Start if c == '[' => self.escape = Escape::Csi,
                Escape::Start => self.escape = Escape::Text,
                Escape::Csi if c == 'm' && colours => {
                    let params: Vec<u16> = self
                        .params
                        .split([';', ':'])
                        .filter(|s| !s.is_empty())
                        .filter_map(|s| s.parse().ok())
                        .collect();
                    let mut next = style;
                    next.apply(&params);
                    if next != style {
                        flush(&mut out, &mut chunk, &style, &mut open);
                        if open {
                            out.push_str("</span>");
                            open = false;
                        }
                        style = next;
                    }
                    self.params.clear();
                    self.escape = Escape::Text;
                }
                Escape::Csi | Escape::LongCsi if ('\x40'..='\x7e').contains(&c) => {
                    self.params.clear();
                    self.escape = Escape::Text;
                }
                Escape::Csi if self.params.len() < 128 => self.params.push(c),
                Escape::Csi => self.escape = Escape::LongCsi,
                Escape::LongCsi => {}
            }
        }
        flush(&mut out, &mut chunk, &style, &mut open);
        if open {
            out.push_str("</span>");
        }
        self.style = style;
        out
    }
}

/// Text after carriage returns, as a terminal shows it: on each line,
/// only the text after the last `\r` is left (progress bars). The escape
/// codes of the text that is written over still apply, so they are kept.
pub(crate) fn apply_carriage_returns(s: &str) -> Cow<'_, str> {
    // CRLF line ends write over nothing (the HTML parser makes them LF).
    let bytes = s.as_bytes();
    let is_lone_cr = |at: usize| bytes.get(at + 1) != Some(&b'\n');
    if !bytes.iter().enumerate().any(|(at, &b)| b == b'\r' && is_lone_cr(at)) {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len());
    for (i, line) in s.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let line = line.strip_suffix('\r').unwrap_or(line);
        let (over, last) = line.rsplit_once('\r').unwrap_or(("", line));
        keep_escapes(&mut out, over);
        out.push_str(last);
    }
    out.into()
}

/// The `ESC [ … final` sequences in `text`, in order.
fn keep_escapes(out: &mut String, text: &str) {
    let mut rest = text;
    while let Some(at) = rest.find("\x1b[") {
        let tail = &rest[at + 2..];
        let end = tail.find(|c| ('\x40'..='\x7e').contains(&c)).map_or(tail.len(), |i| i + 1);
        out.push_str(&rest[at..at + 2 + end]);
        rest = &tail[end..];
    }
}
