//! Markdown in blocks for an agent's messages: paragraphs, headings, lists, quotes, fenced code, and inline bold,
//! code and links. Marks underline ranges of the text (the sentences a card answers); each drawn piece of a mark is a
//! region named `mark:<id>`, so a pointer or the focus can land on it.

use crate::color::Color;
use crate::screen::{Attrs, Bg, Screen, width};
use crate::text::{Line, Run, md_runs, wrap_runs};
use crate::theme::Tok;
use crate::widgets::{HALF, ROUND};

/// A range of the message the host marks: its id and the exact text it covers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    pub id: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
enum Block {
    Para(String),
    Heading(String),
    Item { bullet: String, text: String, depth: i32 },
    Quote(String),
    Code(Vec<String>),
}

fn blocks(source: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut para: Vec<&str> = Vec::new();
    let mut lines = source.lines().peekable();
    let flush = |para: &mut Vec<&str>, out: &mut Vec<Block>| {
        if !para.is_empty() {
            out.push(Block::Para(para.join(" ")));
            para.clear();
        }
    };
    while let Some(line) = lines.next() {
        let trimmed = line.trim_start();
        let indent = (line.len() - trimmed.len()) as i32;
        if trimmed.starts_with("```") {
            flush(&mut para, &mut out);
            let mut code = Vec::new();
            for l in lines.by_ref() {
                if l.trim_start().starts_with("```") {
                    break;
                }
                code.push(l.to_owned());
            }
            out.push(Block::Code(code));
        } else if trimmed.is_empty() {
            flush(&mut para, &mut out);
        } else if let Some(h) = trimmed.strip_prefix('#') {
            flush(&mut para, &mut out);
            out.push(Block::Heading(h.trim_start_matches('#').trim().to_owned()));
        } else if let Some(q) = trimmed.strip_prefix('>') {
            flush(&mut para, &mut out);
            out.push(Block::Quote(q.trim().to_owned()));
        } else if let Some(rest) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            flush(&mut para, &mut out);
            out.push(Block::Item { bullet: "•".into(), text: rest.to_owned(), depth: indent / 2 });
        } else if let Some((n, rest)) =
            trimmed.split_once(". ").filter(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        {
            flush(&mut para, &mut out);
            out.push(Block::Item { bullet: format!("{n}."), text: rest.to_owned(), depth: indent / 2 });
        } else if let Some(Block::Item { text, .. }) = out.last_mut().filter(|_| para.is_empty() && indent > 0) {
            text.push(' ');
            text.push_str(trimmed);
        } else {
            para.push(trimmed);
        }
    }
    flush(&mut para, &mut out);
    out
}

/// Inline runs with links (`[text](url)`) and marks split out of plain text.
fn runs(text: &str, marks: &[Mark]) -> Vec<(String, Run)> {
    let mut out = Vec::new();
    for (t, kind) in md_runs(text) {
        if kind != Run::Plain {
            out.push((t, kind));
            continue;
        }
        let mut rest = t.as_str();
        while let Some(open) = rest.find('[') {
            let Some(close) = rest[open..].find("](").map(|c| open + c) else { break };
            let Some(end) = rest[close..].find(')').map(|e| close + e) else { break };
            out.push((rest[..open].to_owned(), Run::Plain));
            out.push((rest[open + 1..close].to_owned(), Run::Link));
            rest = &rest[end + 1..];
        }
        out.push((rest.to_owned(), Run::Plain));
    }
    // marks: the first occurrence of each mark's text in a plain or bold run
    for (i, mark) in marks.iter().enumerate() {
        if mark.text.is_empty() {
            continue;
        }
        if let Some(pos) = out.iter().position(|(t, k)| matches!(k, Run::Plain | Run::Bold) && t.contains(&mark.text)) {
            let (t, _) = out.remove(pos);
            let at = t.find(&mark.text).unwrap_or(0);
            let parts = [
                (t[..at].to_owned(), Run::Plain),
                (mark.text.clone(), Run::Mark(i as u16)),
                (t[at + mark.text.len()..].to_owned(), Run::Plain),
            ];
            for (k, p) in parts.into_iter().enumerate() {
                out.insert(pos + k, p);
            }
        }
    }
    out.retain(|(t, _)| !t.is_empty());
    out
}

/// What [`markdown`] drew: its rows and where each mark's pieces sit (mark index, x, y, width).
#[derive(Clone, Debug, Default)]
pub struct Drawn {
    pub rows: i32,
    pub marks: Vec<(usize, i32, i32, i32)>,
}

fn draw_line(
    s: &mut Screen,
    x: i32,
    y: i32,
    line: &Line,
    fg: Tok,
    attrs: Attrs,
    focus: Option<usize>,
    drawn: &mut Drawn,
) {
    let caps = if s.round { ROUND } else { HALF };
    let mut cx = x;
    for (t, kind) in line {
        let a = if *kind == Run::Bold { attrs.with(Attrs::BOLD) } else { attrs };
        match kind {
            Run::Code => {
                if s.is16() {
                    cx += s.put(cx, y, t, Some(Color::Ansi(6)), Bg::Keep, a);
                    continue;
                }
                let under = s.bg_at(cx, y);
                let well = s.tok(Tok::Inset, under);
                s.put(cx, y, caps.0, well, Bg::Set(under), Attrs::NONE);
                let c = s.tok(Tok::Fg, well);
                s.put(cx + 1, y, t, c, Bg::Set(well), a);
                s.put(cx + 1 + width(t), y, caps.1, well, Bg::Set(under), Attrs::NONE);
                cx += width(t) + 2;
            }
            Run::Link => {
                let c = s.fgc(Tok::AccentFg, None);
                cx += s.put(cx, y, t, c, Bg::Keep, a.with(Attrs::UNDERLINE));
            }
            Run::Mark(i) => {
                let i = *i as usize;
                let w = width(t);
                let on = focus == Some(i);
                let c = s.fgc(if on { Tok::AccentFg } else { fg }, None);
                let bg = if on { Bg::Set(s.bgc(Tok::AccentTint, s.bg_at(cx, y))) } else { Bg::Keep };
                s.put(cx, y, t, c, bg, a.with(Attrs::UNDERLINE));
                if t != " " {
                    drawn.marks.push((i, cx, y, w));
                }
                cx += w;
            }
            Run::Plain | Run::Bold => {
                let c = s.fgc(fg, None);
                cx += s.put(cx, y, t, c, Bg::Keep, a);
            }
        }
    }
}

/// Draws `source` at (x, y) wrapped to `w`, one blank row between blocks; `focus` highlights one mark. Each mark
/// piece is also a region `mark:<id>`.
pub fn markdown(
    s: &mut Screen,
    x: i32,
    y: i32,
    w: i32,
    source: &str,
    fg: Tok,
    marks: &[Mark],
    focus: Option<usize>,
) -> Drawn {
    let mut drawn = Drawn::default();
    let mut cy = y;
    let all = blocks(source);
    for (bi, block) in all.iter().enumerate() {
        let item = |b: &Block| matches!(b, Block::Item { .. });
        if bi > 0 && !(item(block) && item(&all[bi - 1])) {
            cy += 1;
        }
        match block {
            Block::Para(t) => {
                for line in wrap_runs(&runs(t, marks), w) {
                    draw_line(s, x, cy, &line, fg, Attrs::NONE, focus, &mut drawn);
                    cy += 1;
                }
            }
            Block::Heading(t) => {
                for line in wrap_runs(&runs(t, marks), w) {
                    draw_line(s, x, cy, &line, Tok::Fg, Attrs::BOLD, focus, &mut drawn);
                    cy += 1;
                }
            }
            Block::Quote(t) => {
                for line in wrap_runs(&runs(t, marks), w - 2) {
                    let c = s.fgc(Tok::LineStrong, None);
                    s.put(x, cy, "│", c, Bg::Keep, Attrs::NONE);
                    draw_line(s, x + 2, cy, &line, Tok::FgMuted, Attrs::ITALIC, focus, &mut drawn);
                    cy += 1;
                }
            }
            Block::Item { bullet, text, depth } => {
                let ix = x + depth * 2;
                let bw = width(bullet) + 1;
                let c = s.fgc(Tok::FgSubtle, None);
                s.put(ix, cy, bullet, c, Bg::Keep, Attrs::NONE);
                for line in wrap_runs(&runs(text, marks), w - (ix - x) - bw) {
                    draw_line(s, ix + bw, cy, &line, fg, Attrs::NONE, focus, &mut drawn);
                    cy += 1;
                }
            }
            Block::Code(lines) => {
                let fill = s.bgc(Tok::Inset, None);
                for l in lines {
                    s.fill(x, cy, w, 1, fill);
                    let c = s.fgc(Tok::Fg, fill);
                    let shown: String = l.chars().take((w - 2).max(0) as usize).collect();
                    s.put(x + 1, cy, &shown, c, Bg::Keep, Attrs::NONE);
                    cy += 1;
                }
            }
        }
    }
    drawn.rows = (cy - y).max(1);
    for &(i, mx, my, mw) in &drawn.marks {
        if let Some(m) = marks.get(i) {
            s.region(&format!("mark:{}", m.id), mx, my, mw, 1);
        }
    }
    drawn
}

/// Rows [`markdown`] takes at width `w`.
pub fn markdown_rows(source: &str, w: i32) -> i32 {
    let mut scratch = Screen::with_default_base(w.max(1), 400, crate::Scheme::Dark, crate::Depth::TrueColor);
    markdown(&mut scratch, 0, 0, w, source, Tok::Fg, &[], None).rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Depth, Scheme};

    #[test]
    fn blocks_and_marks() {
        let mut s = Screen::with_default_base(40, 20, Scheme::Dark, Depth::TrueColor);
        let marks = [Mark { id: "c1".into(), text: "push to main".into() }];
        let d =
            markdown(&mut s, 0, 0, 40, "Ready to push to main.\n\n- one\n- two\n\n```\nls\n```", Tok::Fg, &marks, None);
        let lines: Vec<String> = s.plain().lines().map(|l| l.trim_end().to_owned()).collect();
        assert_eq!(lines[..6], ["Ready to push to main.", "", "• one", "• two", "", " ls"], "{lines:?}");
        assert_eq!(d.marks.iter().map(|m| m.3).sum::<i32>(), 10, "three words, no spaces: {:?}", d.marks);
        assert!(s.region_of("mark:c1").is_some());
        assert_eq!(d.rows, 6);
    }
}
