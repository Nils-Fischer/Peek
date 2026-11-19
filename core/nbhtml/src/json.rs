/// Add line breaks at brackets and commas. Keep the bytes in strings,
/// comments and numbers. Stop if indentation would make the file too large.
pub(crate) fn indent(text: &str) -> Option<String> {
    let input = text.as_bytes();
    let limit = text.len().saturating_add(16 << 20).min(crate::TEXT_LIMIT);
    let mut out = Vec::with_capacity(text.len());
    let (mut at, mut depth, mut pending) = (0, 0usize, false);
    // The last token other than white space: `{` or `[`, or a `//` comment.
    let (mut after_open, mut after_comment) = (false, false);
    while let Some(&byte) = input.get(at) {
        if pending && byte.is_ascii_whitespace() {
            at += 1;
            continue;
        }
        if matches!(byte, b'}' | b']') {
            depth = depth.saturating_sub(1);
            while out.last().is_some_and(u8::is_ascii_whitespace) {
                out.pop();
            }
            // A line comment must keep its line end, or it hides the bracket.
            if after_comment || (!out.is_empty() && !after_open) {
                new_line(&mut out, depth);
            }
        } else if pending {
            new_line(&mut out, depth);
        }
        pending = matches!(byte, b'{' | b'[' | b',');
        if matches!(byte, b'{' | b'[') {
            depth += 1;
        }
        let len = match &input[at..] {
            [quote @ (b'"' | b'\''), rest @ ..] => string_end(rest, *quote) + 1,
            [b'/', b'/', rest @ ..] => rest.iter().position(|b| matches!(b, b'\r' | b'\n')).unwrap_or(rest.len()) + 2,
            [b'/', b'*', rest @ ..] => {
                rest.windows(2).position(|bytes| bytes == b"*/").map_or(rest.len() + 2, |i| i + 4)
            }
            _ => 1,
        };
        if out.len() + len > limit {
            return None;
        }
        if !byte.is_ascii_whitespace() {
            after_open = matches!(byte, b'{' | b'[');
            after_comment = input[at..].starts_with(b"//");
        }
        out.extend_from_slice(&input[at..at + len]);
        at += len;
    }
    String::from_utf8(out).ok()
}

fn new_line(out: &mut Vec<u8>, depth: usize) {
    out.push(b'\n');
    out.extend(std::iter::repeat_n(b' ', 2 * depth.min(32)));
}

fn string_end(bytes: &[u8], quote: u8) -> usize {
    let mut iter = bytes.iter().enumerate();
    while let Some((i, &byte)) = iter.next() {
        if byte == quote {
            return i + 1;
        }
        if byte == b'\\' {
            iter.next();
        }
    }
    bytes.len()
}
