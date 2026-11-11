//! ANSI SGR escape codes (kernel tracebacks, colored stdout) to HTML spans.
//! Carriage returns overwrite the line, so progress bars show their last state.

use std::fmt::Write;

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
                        if p == 38 { self.fg = Some(c) } else { self.bg = Some(c) }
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
fn extended_color(rest: &[u16]) -> (Option<Color>, usize) {
    match rest {
        [5, n, ..] => (Some(color_256(*n as u8)), 2),
        [2, r, g, b, ..] => (Some(Color::Rgb(*r as u8, *g as u8, *b as u8)), 4),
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
    let text = apply_carriage_returns(input);
    let mut out = String::with_capacity(text.len() + 64);
    let mut style = Style::default();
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

    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\x1b' {
            chunk.push(c);
            continue;
        }
        if chars.peek() != Some(&'[') {
            chars.next(); // two-byte escape: drop it
            continue;
        }
        chars.next();
        let mut seq = String::new();
        let mut fin = None;
        for c in chars.by_ref() {
            if ('\x40'..='\x7e').contains(&c) {
                fin = Some(c);
                break;
            }
            seq.push(c);
        }
        if fin != Some('m') {
            continue; // cursor movement etc.: ignore
        }
        let params: Vec<u16> = seq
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
    }
    flush(&mut out, &mut chunk, &style, &mut open);
    if open {
        out.push_str("</span>");
    }
    out
}

fn apply_carriage_returns(s: &str) -> String {
    if !s.contains('\r') {
        return s.to_string();
    }
    s.split('\n')
        .map(|line| {
            let line = line.strip_suffix('\r').unwrap_or(line);
            line.rsplit('\r').next().unwrap_or(line)
        })
        .collect::<Vec<_>>()
        .join("\n")
}
