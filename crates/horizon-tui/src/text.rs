//! Inline Markdown runs and word wrap at cell width.

use crate::screen::width;

/// How a run of inline Markdown draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Run {
    Plain,
    Bold,
    /// An inline code span: a well pill, never broken across lines.
    Code,
    /// A link's text.
    Link,
    /// A marked range: the index of its mark.
    Mark(u16),
}

/// Splits inline Markdown into runs: `**bold**`, `` `code` ``, and plain text between them.
pub fn md_runs(md: &str) -> Vec<(String, Run)> {
    let mut out = Vec::new();
    let mut plain = String::new();
    let mut rest = md;
    while !rest.is_empty() {
        let span = if let Some(body) = rest.strip_prefix("**") {
            // `**` + one or more non-`*` + `**`
            body.find('*').filter(|&j| j > 0 && body[j..].starts_with("**")).map(|j| (Run::Bold, &body[..j], j + 4))
        } else if let Some(body) = rest.strip_prefix('`') {
            body.find('`').filter(|&j| j > 0).map(|j| (Run::Code, &body[..j], j + 2))
        } else {
            None
        };
        match span {
            Some((kind, text, len)) => {
                if !plain.is_empty() {
                    out.push((std::mem::take(&mut plain), Run::Plain));
                }
                out.push((text.to_owned(), kind));
                rest = &rest[len..];
            }
            None => {
                let ch = rest.chars().next().unwrap_or_default();
                plain.push(ch);
                rest = &rest[ch.len_utf8()..];
            }
        }
    }
    if !plain.is_empty() {
        out.push((plain, Run::Plain));
    }
    out
}

/// A line of runs.
pub type Line = Vec<(String, Run)>;

/// Greedy word wrap over runs at `w` columns. Spaces stay as their own runs; code spans never break and count
/// their two caps. Always at least one (possibly empty) line.
pub fn wrap_runs(runs: &[(String, Run)], w: i32) -> Vec<Line> {
    let mut words: Vec<(String, Run)> = Vec::new();
    for (text, kind) in runs {
        if *kind == Run::Code {
            // a code span wider than the line breaks into pieces that fit (with their two caps)
            let chars: Vec<char> = text.chars().collect();
            let room = (w - 2).max(1) as usize;
            if width(text) + 2 > w && w > 4 {
                for piece in chars.chunks(room) {
                    words.push((piece.iter().collect(), *kind));
                }
            } else {
                words.push((text.clone(), *kind));
            }
            continue;
        }
        let mut word = String::new();
        for ch in text.chars() {
            if ch == ' ' {
                if !word.is_empty() {
                    words.push((std::mem::take(&mut word), *kind));
                }
                words.push((" ".to_owned(), *kind));
            } else {
                word.push(ch);
            }
        }
        if !word.is_empty() {
            words.push((word, *kind));
        }
    }
    let mut lines = Vec::new();
    let mut cur: Line = Vec::new();
    let mut n = 0;
    for (t, kind) in words {
        let tw = width(&t) + if kind == Run::Code { 2 } else { 0 };
        if t == " " {
            if !cur.is_empty() {
                cur.push((t, kind));
                n += 1;
            }
            continue;
        }
        if n + tw > w && !cur.is_empty() {
            while cur.last().is_some_and(|(s, _)| s == " ") {
                cur.pop();
            }
            lines.push(std::mem::take(&mut cur));
            n = 0;
        }
        cur.push((t, kind));
        n += tw;
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    if lines.is_empty() {
        lines.push(Vec::new());
    }
    lines
}

/// Wraps plain text (no Markdown) and returns each line's text.
pub fn wrap_plain(text: &str, w: i32) -> Vec<String> {
    wrap_runs(&[(text.to_owned(), Run::Plain)], w)
        .into_iter()
        .map(|line| line.into_iter().map(|(s, _)| s).collect())
        .collect()
}

/// Joins a line's runs back into text.
pub fn line_text(line: &Line) -> String {
    line.iter().map(|(s, _)| s.as_str()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_split_bold_and_code() {
        let r = md_runs("**1.** Put `KEY` in **x*y** `` end");
        assert_eq!(r[0], ("1.".into(), Run::Bold));
        assert_eq!(r[1], (" Put ".into(), Run::Plain));
        assert_eq!(r[2], ("KEY".into(), Run::Code));
        assert_eq!(r[3], (" in **x*y** `` end".into(), Run::Plain));
    }

    #[test]
    fn wrap_keeps_code_whole_and_drops_trailing_spaces() {
        let lines = wrap_runs(&md_runs("Run `payco listen` now please"), 14);
        assert_eq!(line_text(&lines[0]), "Run");
        assert_eq!(line_text(&lines[1]), "payco listen");
        assert_eq!(line_text(&lines[2]), "now please");
    }

    #[test]
    fn code_wider_than_the_line_breaks_into_pieces_that_fit() {
        let lines = wrap_runs(&md_runs("`payco listen`"), 12);
        assert_eq!(lines.iter().map(line_text).collect::<Vec<_>>(), ["payco list", "en"]);
    }
}
