//! The widgets of the approved horizon-tui designs, cell for cell: rounded outline cards, pills with round caps
//! (half blocks without them), outlined fields with the label in the top border, and focus as an outline: fields
//! their own, pills a stadium ring in the cells around them, option rows their │ sides.
//!
//! Every function draws at a position and returns the columns or rows it took; `dry` variants only measure.

use crate::chrome::Shape;
use crate::color::{Color, Rgb, Scheme};
use crate::screen::{Attrs, Bg, Screen, width};
use crate::text::{Run, line_text, md_runs, wrap_plain, wrap_runs};
use crate::theme::Tok;

/// Powerline Extra round caps: a half disc filling the cell's height.
pub const ROUND: (&str, &str) = ("\u{e0b6}", "\u{e0b4}");
/// The fallback: half blocks, square ends.
pub const HALF: (&str, &str) = ("▐", "▌");
/// Thin half circles: the focus ring's sides around a pill.
pub const ARCS: (&str, &str) = ("\u{e0b7}", "\u{e0b5}");

/// A styled run of a pill: text, colour, attributes.
pub type Span = (String, Option<Color>, Attrs);

pub fn span(text: impl Into<String>, fg: Option<Color>, attrs: Attrs) -> Span {
    (text.into(), fg, attrs)
}

fn ansi(i: u8) -> Option<Color> {
    Some(Color::Ansi(i))
}

fn dark(s: &Screen) -> bool {
    s.scheme == Scheme::Dark
}

/// The text cursor's cell colour: the foreground, or the 16-colour default foreground.
fn cursor(s: &Screen) -> Option<Color> {
    s.fgc(Tok::Fg, None).or(if dark(s) { ansi(7) } else { ansi(0) })
}

// ---------- text ----------

/// Inline Markdown at (x, y) wrapped to `w`; returns the rows. Code spans are well pills.
pub fn md(s: &mut Screen, x: i32, y: i32, w: i32, text: &str, fg: Tok, bold: bool, italic: bool) -> i32 {
    let lines = wrap_runs(&md_runs(text), w);
    let caps = if s.round { ROUND } else { HALF };
    for (i, line) in lines.iter().enumerate() {
        let ly = y + i as i32;
        let mut cx = x;
        for (t, kind) in line {
            let mut attrs = if bold || *kind == Run::Bold { Attrs::BOLD } else { Attrs::NONE };
            if italic {
                attrs = attrs.with(Attrs::ITALIC);
            }
            if *kind == Run::Code {
                if s.is16() {
                    cx += s.put(cx, ly, t, ansi(6), Bg::Keep, attrs);
                    continue;
                }
                let under = s.bg_at(cx, ly);
                if s.rich {
                    // board f9: a sunken pill under the code's cells
                    let well = s.tok(sunk(s), under);
                    pill_shape(s, cx, ly, width(t) + 2, LINE_ROWS, well, None);
                    let fg = s.tok(Tok::Fg, well);
                    s.put(cx + 1, ly, t, fg, Bg::Keep, attrs);
                    cx += width(t) + 2;
                    continue;
                }
                let well = s.tok(Tok::Inset, under);
                s.put(cx, ly, caps.0, well, Bg::Set(under), Attrs::NONE);
                let fg = s.tok(Tok::Fg, well);
                s.put(cx + 1, ly, t, fg, Bg::Set(well), attrs);
                s.put(cx + 1 + width(t), ly, caps.1, well, Bg::Set(under), Attrs::NONE);
                cx += width(t) + 2;
            } else {
                let c = s.fgc(fg, None);
                cx += s.put(cx, ly, t, c, Bg::Keep, attrs);
            }
        }
    }
    lines.len() as i32
}

/// Rows `md` takes.
pub fn md_rows(text: &str, w: i32) -> i32 {
    wrap_runs(&md_runs(text), w).len() as i32
}

/// The AI gradient across text, one colour per cell (ai-text-1 → ai-text-2 at 55% → ai-text-3).
pub fn grad(s: &mut Screen, x: i32, y: i32, text: &str, attrs: Attrs) -> i32 {
    if s.is16() {
        return s.put(x, y, text, ansi(13), Bg::Keep, attrs);
    }
    let (a, b, c) = (s.tok(Tok::AiText1, None), s.tok(Tok::AiText2, None), s.tok(Tok::AiText3, None));
    let chars: Vec<char> = text.chars().collect();
    let n = (chars.len() as f64 - 1.0).max(1.0);
    let mut cx = x;
    for (i, ch) in chars.iter().enumerate() {
        let t = i as f64 / n;
        let col = if t <= 0.55 { s.mix(b, a, t / 0.55) } else { s.mix(c, b, (t - 0.55) / 0.45) };
        cx += s.put(cx, y, &ch.to_string(), col, Bg::Keep, attrs);
    }
    cx - x
}

/// Text in capitals, in `tok` (fg-subtle by default).
pub fn caps(s: &mut Screen, x: i32, y: i32, text: &str, tok: Tok) -> i32 {
    let c = s.fgc(tok, None);
    s.put(x, y, &text.to_uppercase(), c, Bg::Keep, Attrs::NONE)
}

// ---------- surfaces ----------

/// A rounded outline ╭─╮ │ │ ╰─╯ with `h` rows inside. No fill unless `fill`: then the inside is filled and half a
/// cell of background shows between line and fill. `ring_color` overrides the line colour.
pub fn card(
    s: &mut Screen,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    fill: Option<Tok>,
    ring: Option<Tok>,
    ring_color: Option<Color>,
    name: Option<&str>,
) {
    let under = s.bg_at(x, y);
    let default_ring = if dark(s) { Tok::Line } else { Tok::LineStrong };
    let col = ring_color.or(s.fgc(ring.unwrap_or(default_ring), under));
    if let Some(f) = fill
        && !s.is16()
    {
        let c = s.tok(f, under);
        s.fill(x + 1, y + 1, w - 2, h, c);
    }
    let mid = "─".repeat((w - 2).max(0) as usize);
    s.put(x, y, &format!("╭{mid}╮"), col, Bg::Keep, Attrs::NONE);
    for yy in y + 1..y + 1 + h {
        s.put(x, yy, "│", col, Bg::Keep, Attrs::NONE);
        s.put(x + w - 1, yy, "│", col, Bg::Keep, Attrs::NONE);
    }
    s.put(x, y + h + 1, &format!("╰{mid}╯"), col, Bg::Keep, Attrs::NONE);
    if let Some(n) = name {
        s.region(n, x, y, w, h + 2);
    }
}

/// A plain outline card.
pub fn outline(s: &mut Screen, x: i32, y: i32, w: i32, h: i32, name: Option<&str>) {
    card(s, x, y, w, h, None, None, None, name);
}

/// A Unicode icon in the screen's icon set: under `Screen::nerd`, the Material Design glyph Symbols Nerd Font
/// draws for it (nf-md); other glyphs pass through.
pub fn nf<'a>(s: &Screen, g: &'a str) -> &'a str {
    if !s.nerd {
        return g;
    }
    match g {
        "◉" => "\u{F043E}",
        "○" => "\u{F012F}",
        "✓" => "\u{F012C}",
        "◶" => "\u{F0150}",
        "⊘" => "\u{F073A}",
        "✕" => "\u{F0156}",
        "✎" => "\u{F0CB6}",
        "▶" => "\u{F040A}",
        "➜" => "\u{F048A}",
        "⊕" => "\u{F059F}",
        "↑" => "\u{F005D}",
        "↓" => "\u{F0045}",
        "⚠" => "\u{F002A}",
        "ℹ" => "\u{F02FD}",
        "⌸" => "\u{F0219}",
        "◫" => "\u{F018F}",
        "▾" => "\u{F0140}",
        "▴" => "\u{F0143}",
        "⋯" => "\u{F0365}",
        "☐" => "\u{F0131}",
        "☑" => "\u{F0132}",
        "⊡" => "\u{F0976}",
        "⌕" => "\u{F0349}",
        "⌫" => "\u{F0A7A}",
        "↗" => "\u{F0337}",
        "✶" => "\u{F04CE}",
        _ => g,
    }
}

/// FileDrop's icon: Material Design's upload under `Screen::nerd`, else ↑.
pub const UPLOAD: (&str, &str) = ("\u{F0552}", "↑");
/// A file chip's mark, the web's git-commit icon, under `Screen::nerd`; else ⌸.
pub const COMMIT: (&str, &str) = ("\u{F0718}", "⌸");

/// A colour as pixels take it (ANSI colours have none: 16-colour panes draw no chrome).
fn rgb(c: Option<Color>) -> Option<Rgb> {
    match c {
        Some(Color::Rgb(c)) => Some(c),
        _ => None,
    }
}

/// The sunken fill of a field, a code area or a segmented track: the inset black in dark; in light, the cells'
/// white (on their grey card) or, in the rich mode on the web's white card, the field grey.
fn sunk(s: &Screen) -> Tok {
    if dark(s) {
        Tok::Inset
    } else if s.rich {
        Tok::Field
    } else {
        Tok::Surface
    }
}

/// Two colours a reader can't tell apart (OKLab distance under 0.02).
fn near(a: Rgb, b: Rgb) -> bool {
    let ([l, a1, b1], [l2, a2, b2]) = (crate::color::oklab(a), crate::color::oklab(b));
    ((l - l2).powi(2) + (a1 - a2).powi(2) + (b1 - b2).powi(2)).sqrt() < 0.02
}

/// A card, `h` rows inside: a raised fill with notched corners, ▗▄▖ above and ▝▀▘ below, so the fill starts half a
/// row in, as HorizonUI's raised card sits on its canvas. Dark: the surface on the canvas; light (terminals are
/// white): the canvas grey. 16 colours have no fills, so there it stays the rounded outline.
pub fn card_frame(s: &mut Screen, x: i32, y: i32, w: i32, h: i32, name: Option<&str>) {
    if s.is16() {
        outline(s, x, y, w, h, name);
        return;
    }
    let under = s.bg_at(x, y);
    // light: the canvas grey on a white terminal; on a terminal that is itself about that grey, the web's own white
    // card on its canvas
    let tok = if dark(s) {
        Tok::Surface
    } else {
        if near(s.base, Tok::Canvas.value(Scheme::Light).rgb) { Tok::Surface } else { Tok::Canvas }
    };
    if s.rich {
        // pixels, as board f1's rich column: the fill with the web's 14 px corners and its 1 px line, half a row in
        // from the rows the notches take in cells; in light, the web's own white card with its line
        let fill = s.tok(if dark(s) { Tok::Surface } else { Tok::Raised }, under);
        let line = s.tok(if dark(s) { Tok::LineSoft } else { Tok::Line }, fill);
        s.chrome.push(Shape::rect(x as f32, y as f32 + 0.5, w as f32, (h + 1) as f32, 14.0, rgb(fill), rgb(line)));
        s.mark(x, y, w, h + 2, fill);
        if let Some(n) = name {
            s.region(n, x, y, w, h + 2);
        }
        return;
    }
    let fill = s.tok(tok, under);
    let mid = (w - 2).max(0) as usize;
    s.put(x, y, &format!("▗{}▖", "▄".repeat(mid)), fill, Bg::Set(under), Attrs::NONE);
    s.fill(x, y + 1, w, h, fill);
    s.put(x, y + h + 1, &format!("▝{}▘", "▀".repeat(mid)), fill, Bg::Set(under), Attrs::NONE);
    if let Some(n) = name {
        s.region(n, x, y, w, h + 2);
    }
}

/// Focus on a row inside an outline: that row's two │ in the focus-ring colour.
pub fn side_focus(s: &mut Screen, x: i32, y: i32, w: i32) {
    let ring = s.fgc(Tok::FocusRing, None);
    s.put(x, y, "│", ring, Bg::Keep, Attrs::NONE);
    s.put(x + w - 1, y, "│", ring, Bg::Keep, Attrs::NONE);
}

/// A horizontal rule.
pub fn hline(s: &mut Screen, x: i32, y: i32, w: i32, tok: Tok, ch: &str) {
    let c = s.fgc(tok, s.bg_at(x, y));
    if s.rich
        && ch == "─"
        && let Some(color) = rgb(c)
    {
        s.chrome.push(Shape::Line { x: x as f32, y: y as f32, w: w as f32, color });
        return;
    }
    s.put(x, y, &ch.repeat(w.max(0) as usize), c, Bg::Keep, Attrs::NONE);
}

/// A scroll bar: ┃ for the visible part, │ for the rest.
pub fn scrollbar(s: &mut Screen, x: i32, y: i32, h: i32, start: i32, size: i32) {
    for i in 0..h {
        let on = start <= i && i < start + size;
        let c = s.fgc(if on { Tok::FgSubtle } else { Tok::LineSoft }, None);
        s.put(x, y + i, if on { "┃" } else { "│" }, c, Bg::Keep, Attrs::NONE);
    }
}

// ---------- the rich mode: pixels under the text ----------

/// Rich-mode pill heights in rows, centred on the text's row, from HorizonUI's own sizes at a 17 px row: a key
/// (32 px) and a segmented track take the free half rows above and below them (their focus ring's rows); a badge
/// or a chip a little; a field, its label above it, none.
pub const KEY_ROWS: f32 = 1.6;
pub const CHIP_ROWS: f32 = 1.2;
pub const TRACK_ROWS: f32 = 1.7;
pub const SEGMENT_ROWS: f32 = 1.3;
pub const LINE_ROWS: f32 = 0.84;

/// A rich-mode rounded rectangle from cell colours (ANSI colours have none: 16-colour panes draw no chrome).
#[allow(clippy::too_many_arguments)]
fn rect_shape(s: &mut Screen, x: f32, y: f32, w: f32, h: f32, r: f32, fill: Option<Color>, line: Option<Color>) {
    if fill.is_none() && line.is_none() {
        return;
    }
    s.chrome.push(Shape::rect(x, y, w, h, r, rgb(fill), rgb(line)));
}

/// A filled block over rows `y..y + h` (its notch rows included): in cells ▗▄▖, the fill, ▝▀▘; in the rich mode a
/// rounded rectangle (`r` px, a 1 px `line`) from the middle of its first row to the middle of its last, its cells
/// marked with the fill.
#[allow(clippy::too_many_arguments)]
pub fn block(s: &mut Screen, x: i32, y: i32, w: i32, h: i32, fill: Option<Color>, line: Option<Color>, r: f32) {
    if s.rich {
        rect_shape(s, x as f32, y as f32 + 0.5, w as f32, (h - 1) as f32, r, fill, line);
        if fill.is_some() {
            s.mark(x, y, w, h, fill);
        }
        return;
    }
    if fill.is_none() {
        return;
    }
    let n = (w - 2).max(0) as usize;
    let top = s.bg_at(x, y);
    s.put(x, y, &format!("▗{}▖", "▄".repeat(n)), fill, Bg::Set(top), Attrs::NONE);
    s.fill(x, y + 1, w, h - 2, fill);
    let bottom = s.bg_at(x, y + h - 1);
    s.put(x, y + h - 1, &format!("▝{}▘", "▀".repeat(n)), fill, Bg::Set(bottom), Attrs::NONE);
}

/// The rich mode's pill: a stadium across `w` cells, `h` rows tall centred on row `y`, a little inside the cell
/// edges; its row's cells marked with the fill.
#[allow(clippy::too_many_arguments)]
fn pill_shape(s: &mut Screen, x: i32, y: i32, w: i32, h: f32, fill: Option<Color>, line: Option<Color>) {
    let top = y as f32 + 0.5 - h / 2.0;
    rect_shape(s, x as f32 + 0.1, top, w as f32 - 0.2, h, h * 8.5, fill, line);
    if fill.is_some() {
        s.mark(x, y, w, 1, fill);
    }
}

/// The rich mode's focus ring around a pill `h` rows tall on row `y`, cells x0..=x1: 2 px, a little outside it.
fn ring_shape(s: &mut Screen, x0: i32, x1: i32, y: i32, h: f32) {
    if let Some(c) = rgb(s.fgc(Tok::FocusRing, None)) {
        let rh = h + 0.52;
        s.chrome.push(Shape::Rect {
            x: x0 as f32 - 0.35,
            y: y as f32 + 0.5 - rh / 2.0,
            w: (x1 - x0) as f32 + 1.7,
            h: rh,
            r: rh * 8.5,
            fill: None,
            line: Some(c),
            line_w: 2.0,
            line_alpha: 1.0,
            dash: false,
        });
    }
}

/// The Lucide icon the rich mode draws for an icon glyph (Unicode, or Nerd Font's Material Design one).
pub fn lucide_name(glyph: &str) -> Option<&'static str> {
    Some(match glyph {
        "✓" | "\u{F012C}" => "check",
        "◶" | "\u{F0150}" => "clock",
        "⊘" | "\u{F073A}" => "ban",
        "✕" | "\u{F0156}" => "x",
        "✎" | "\u{F0CB6}" => "pencil",
        "▶" | "\u{F040A}" => "play",
        "➜" | "\u{F048A}" => "send-horizontal",
        "⊕" | "\u{F059F}" => "globe",
        "↑" | "\u{F005D}" => "arrow-up",
        "↓" | "\u{F0045}" => "arrow-down",
        "⚠" | "\u{F002A}" => "triangle-alert",
        "ℹ" | "\u{F02FD}" => "info",
        "⌸" | "\u{F0219}" => "file-text",
        "◫" | "\u{F018F}" => "copy",
        "▾" | "\u{F0140}" => "chevron-down",
        "▴" | "\u{F0143}" => "chevron-up",
        "⋯" | "\u{F0365}" => "message-square",
        "⊡" | "\u{F0976}" => "image",
        "⌕" | "\u{F0349}" => "search",
        "⌫" | "\u{F0A7A}" => "trash-2",
        "↗" | "\u{F0337}" => "link",
        "✶" | "\u{F04CE}" => "star",
        "+" => "plus",
        "\u{F0718}" => "git-commit-horizontal",
        "\u{F0552}" => "upload",
        "\u{F05D6}" => "circle-alert",
        _ => return None,
    })
}

/// An icon at (x, y): its glyph in the pane's icon set, or in the rich mode Lucide's drawing under a blank cell.
pub fn icon_at(s: &mut Screen, x: i32, y: i32, glyph: &str, color: Option<Color>) {
    if s.rich
        && let (Some(name), Some(c)) = (lucide_name(glyph), rgb(color))
    {
        s.chrome.push(Shape::Icon { x: x as f32, y: y as f32, name, color: c });
        s.put(x, y, " ", None, Bg::Keep, Attrs::NONE);
        return;
    }
    let g = nf(s, glyph);
    s.put(x, y, g, color, Bg::Keep, Attrs::NONE);
}

/// A radio at (x, y): ◉ in fg or ○ in line-strong (Nerd Font's radiobox_marked and filled circle); in the rich mode
/// the web's: an ink disc with an on-ink dot, or an inset disc with a line.
pub fn radio(s: &mut Screen, x: i32, y: i32, on: bool) {
    if s.rich {
        let (fx, fy) = (x as f32, y as f32);
        if on {
            let ink = rgb(s.tok(Tok::Ink, None));
            let dot = rgb(s.tok(Tok::OnInk, None));
            s.chrome.push(Shape::Circle { x: fx, y: fy, r: 7.0, fill: ink, line: None });
            s.chrome.push(Shape::Circle { x: fx, y: fy, r: 2.6, fill: dot, line: None });
        } else {
            let fill = rgb(s.tok(Tok::Inset, None));
            let line = rgb(s.tok(Tok::Line, None));
            s.chrome.push(Shape::Circle { x: fx, y: fy, r: 7.0, fill, line });
        }
        s.put(x, y, " ", None, Bg::Keep, Attrs::NONE);
        return;
    }
    let c = s.fgc(if on { Tok::Fg } else { Tok::LineStrong }, None);
    s.put(x, y, nf(s, if on { "◉" } else { "○" }), c, Bg::Keep, Attrs::NONE);
}

// ---------- pills ----------

/// The focus ring around the one-row span x0..=x1: thin half circles in the cells left and right, ▁ along the
/// bottom of the row above and ▔ along the top of the row below. Without round glyphs: ▕ ▏ for the sides.
pub fn ring_around(s: &mut Screen, x0: i32, x1: i32, y: i32) {
    let ring = s.fgc(Tok::FocusRing, None);
    if s.rich {
        // a 2 px ring around the one-row pill, as the boards' rich columns draw it
        ring_shape(s, x0, x1, y, LINE_ROWS);
        return;
    }
    let (l, r) = if s.round { ARCS } else { ("▕", "▏") };
    let b = s.bg_at(x0 - 1, y);
    s.put(x0 - 1, y, l, ring, Bg::Set(b), Attrs::NONE);
    let b = s.bg_at(x1 + 1, y);
    s.put(x1 + 1, y, r, ring, Bg::Set(b), Attrs::NONE);
    for cx in x0..=x1 {
        let b = s.bg_at(cx, y - 1);
        s.put(cx, y - 1, "▁", ring, Bg::Set(b), Attrs::NONE);
        let b = s.bg_at(cx, y + 1);
        s.put(cx, y + 1, "▔", ring, Bg::Set(b), Attrs::NONE);
    }
}

/// A pill: a cap, the spans on the fill, a cap. The caps are glyphs in the fill's colour over the background.
/// `rev`: reverse video instead of a fill (16 colours). No fill and not `rev`: a ghost, same width, no caps.
/// Focused: a ring around it, taking the cell left and right and the rows above and below. Returns its width.
pub fn pill(
    s: &mut Screen,
    x: i32,
    y: i32,
    spans: &[Span],
    fill: Option<Color>,
    focused: bool,
    rev: bool,
    name: Option<&str>,
    pad: bool,
) -> i32 {
    pill_h(s, x, y, spans, fill, focused, rev, name, pad, LINE_ROWS)
}

/// [`pill`] whose rich-mode stadium is `h` rows tall (its focus ring around it).
#[allow(clippy::too_many_arguments)]
pub fn pill_h(
    s: &mut Screen,
    x: i32,
    y: i32,
    spans: &[Span],
    fill: Option<Color>,
    focused: bool,
    rev: bool,
    name: Option<&str>,
    pad: bool,
    h: f32,
) -> i32 {
    let under = s.bg_at(x, y);
    let (lc, rc) = if s.round { ROUND } else { HALF };
    let padding = [span(" ", None, Attrs::NONE)];
    let inner: Vec<&Span> =
        if pad { padding.iter().chain(spans.iter()).chain(padding.iter()).collect() } else { spans.iter().collect() };
    let n: i32 = inner.iter().map(|(t, _, _)| width(t)).sum();
    if s.rich && !rev {
        pill_shape(s, x, y, n + 2, h, fill, None);
        let mut cx = x + 1;
        for (t, fg, attrs) in inner {
            cx += s.put(cx, y, t, *fg, Bg::Keep, *attrs);
        }
        if focused {
            ring_shape(s, x, x + n + 1, y, h);
        }
        if let Some(nm) = name {
            s.region(nm, x, y, n + 2, 1);
        }
        return n + 2;
    }
    let has = fill.is_some() || rev;
    let cap = if rev { None } else { fill };
    if has {
        s.put(x, y, lc, cap, Bg::Set(under), Attrs::NONE);
    }
    let mut cx = x + 1;
    for (t, fg, attrs) in inner {
        let a = if rev { attrs.with(Attrs::REVERSE) } else { *attrs };
        let bg = if fill.is_some() && !rev { Bg::Set(fill) } else { Bg::Keep };
        cx += s.put(cx, y, t, *fg, bg, a);
    }
    if has {
        s.put(cx, y, rc, cap, Bg::Set(under), Attrs::NONE);
    }
    if focused {
        ring_around(s, x, x + n + 1, y);
    }
    if let Some(nm) = name {
        s.region(nm, x, y, n + 2, 1);
    }
    n + 2
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyVariant {
    Primary,
    Accent,
    Secondary,
    Ghost,
    Danger,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyState {
    Default,
    Focused,
    Pressed,
    Disabled,
}

/// A key (button) as a pill. Pressed: the pressed overlay on the fill; disabled: a quiet fill with disabled text.
/// 16 colours: filled keys in reverse video, secondary on ANSI 8.
pub fn key(
    s: &mut Screen,
    x: i32,
    y: i32,
    label: &str,
    variant: KeyVariant,
    state: KeyState,
    icon: &str,
    name: Option<&str>,
) -> i32 {
    use KeyVariant::*;
    let text = if icon.is_empty() { label.to_owned() } else { format!("{} {label}", nf(s, icon)) };
    let under = s.bg_at(x, y);
    let (mut fill_tok, fg_tok) = match variant {
        Primary => (Some(Tok::Ink), Tok::OnInk),
        Accent => (Some(Tok::Accent), Tok::FgOnAccent),
        Secondary => (Some(Tok::KeyTop), Tok::Fg),
        Ghost => (None, Tok::FgMuted),
        Danger => (Some(Tok::DangerSolid), Tok::FgOnAccent),
    };
    let focused = state == KeyState::Focused;
    let bold = if variant != Ghost { Attrs::BOLD } else { Attrs::NONE };
    if s.is16() {
        return match (state, variant) {
            (KeyState::Disabled, _) => {
                pill(s, x, y, &[span(text, ansi(8), Attrs::NONE)], None, false, false, name, true)
            }
            (_, Primary | Accent | Danger) => pill(s, x, y, &[span(text, None, bold)], None, focused, true, name, true),
            (_, Secondary) => pill(s, x, y, &[span(text, ansi(15), bold)], ansi(8), focused, false, name, true),
            (_, Ghost) => {
                let a = if focused { Attrs::UNDERLINE } else { Attrs::NONE };
                pill(s, x, y, &[span(text, None, a)], None, focused, false, name, true)
            }
        };
    }
    if fill_tok.is_some() && !dark(s) && variant == Secondary {
        fill_tok = Some(Tok::Well);
    }
    let (fill, fg);
    if state == KeyState::Disabled {
        fill = fill_tok.and_then(|_| s.tok(Tok::LineSoft, under));
        fg = s.tok(Tok::FgDisabled, fill.or(under));
    } else {
        let mut f = fill_tok.and_then(|t| s.tok(t, under));
        if state == KeyState::Pressed {
            f = if f.is_some() && matches!(variant, Primary | Accent | Danger) {
                s.mix(s.tok(Tok::Canvas, None), f, 0.18)
            } else {
                s.tok(Tok::Pressed, f.or(under))
            };
        }
        fill = f;
        fg = if variant == Ghost && matches!(state, KeyState::Focused | KeyState::Pressed) {
            s.tok(Tok::Fg, fill.or(under))
        } else {
            s.tok(fg_tok, fill.or(under))
        };
    }
    let w = pill_h(s, x, y, &[span(text, fg, bold)], fill, focused, false, name, true, KEY_ROWS);
    if s.rich && !icon.is_empty() {
        icon_at(s, x + 2, y, icon, fg);
    }
    w
}

/// A badge's colour family.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Accent,
    Success,
    Warning,
    Danger,
    Info,
    Neutral,
}

impl Tone {
    /// (tint fill, text) tokens.
    pub fn toks(self) -> (Tok, Tok) {
        match self {
            Tone::Accent => (Tok::AccentTint, Tok::AccentFg),
            Tone::Success => (Tok::SuccessTint, Tok::SuccessFg),
            Tone::Warning => (Tok::WarningTint, Tok::WarningFg),
            Tone::Danger => (Tok::DangerTint, Tok::DangerFg),
            Tone::Info => (Tok::InfoTint, Tok::InfoFg),
            Tone::Neutral => (Tok::Selected, Tok::FgMuted),
        }
    }

    /// The tone's solid colour token (an icon, a 16-colour outline).
    pub fn solid(self) -> Tok {
        match self {
            Tone::Accent => Tok::Accent,
            Tone::Success => Tok::Success,
            Tone::Warning => Tok::Warning,
            Tone::Danger => Tok::Danger,
            Tone::Info => Tok::Info,
            Tone::Neutral => Tok::FgMuted,
        }
    }
}

/// A soft badge: a tint pill with the tone's text. 16 colours: the tone's colour, no fill.
/// A tone by its A2UI name; accent for anything else.
pub fn tone_of(name: &str) -> Tone {
    match name {
        "success" => Tone::Success,
        "warning" => Tone::Warning,
        "danger" => Tone::Danger,
        "info" => Tone::Info,
        "neutral" => Tone::Neutral,
        _ => Tone::Accent,
    }
}

/// A card's eyebrow, the row above it as bluedoc's web feed draws it: the kind in caps, a badge, the time at the
/// right end.
pub fn eyebrow(s: &mut Screen, x: i32, y: i32, w: i32, kind: &str, badge_: Option<(&str, Tone)>, when: &str) {
    let mut cx = x + 1;
    if !kind.is_empty() {
        cx += caps(s, cx, y, kind, Tok::FgSubtle) + 2;
    }
    if let Some((label, tone)) = badge_ {
        badge(s, cx, y, label, tone, "", Some("eyebrow-badge"));
    }
    if !when.is_empty() {
        let c = s.fgc(Tok::FgSubtle, None);
        s.put(x + w - 1 - width(when), y, when, c, Bg::Keep, Attrs::NONE);
    }
}

pub fn badge(s: &mut Screen, x: i32, y: i32, label: &str, tone: Tone, icon: &str, name: Option<&str>) -> i32 {
    let text = if icon.is_empty() { label.to_owned() } else { format!("{} {label}", nf(s, icon)) };
    let (tint_tok, fg_tok) = tone.toks();
    if s.is16() {
        let col = if tone == Tone::Neutral { ansi(8) } else { ansi(fg_tok.ansi().unwrap_or(7)) };
        return pill(s, x, y, &[span(text, col, Attrs::NONE)], None, false, false, name, false);
    }
    let tint = s.tok(tint_tok, s.bg_at(x, y));
    let fg = s.tok(fg_tok, tint);
    let w = pill_h(s, x, y, &[span(text, fg, Attrs::NONE)], tint, false, false, name, false, CHIP_ROWS);
    if s.rich && !icon.is_empty() {
        icon_at(s, x + 1, y, icon, fg);
    }
    w
}

/// A neutral chip (fidelity board f5): a key-top pill (well in light), the icon in subtle, the label in muted, an
/// optional detail and × to remove.
pub fn tag(
    s: &mut Screen,
    x: i32,
    y: i32,
    label: &str,
    icon: &str,
    remove: bool,
    name: Option<&str>,
    focused: bool,
    detail: &str,
) -> i32 {
    let mut parts: Vec<(String, Tok)> = Vec::new();
    if !icon.is_empty() {
        parts.push((format!("{} ", nf(s, icon)), Tok::FgSubtle));
    }
    parts.push((label.to_owned(), Tok::FgMuted));
    if !detail.is_empty() {
        parts.push((format!("  {detail}"), Tok::FgSubtle));
    }
    if remove {
        parts.push(("  ×".to_owned(), Tok::FgSubtle));
    }
    if s.is16() {
        let spans: Vec<Span> = parts
            .into_iter()
            .map(|(t, k)| span(t, ansi(if k == Tok::FgMuted { 15 } else { 7 }), Attrs::NONE))
            .collect();
        return pill(s, x, y, &spans, ansi(8), focused, false, name, false);
    }
    let fill = s.tok(if dark(s) { Tok::KeyTop } else { Tok::Well }, s.bg_at(x, y));
    let spans: Vec<Span> = parts.into_iter().map(|(t, k)| span(t, s.tok(k, fill), Attrs::NONE)).collect();
    let w = pill_h(s, x, y, &spans, fill, focused, false, name, false, CHIP_ROWS);
    if s.rich && !icon.is_empty() {
        let c = s.tok(Tok::FgSubtle, fill);
        icon_at(s, x + 1, y, icon, c);
    }
    w
}

/// SegmentedControl, cell for cell as fidelity board f4: a sunken track pill; each segment its text with two cells
/// each side (its cap's and a space), so picking moves nothing; the picked one a key-top pill (white in light) in
/// its own cells, its text in fg, the others in fg-muted. The focus ring goes on last, its arcs on the segment's cap
/// cells. 16 colours: the picked segment in reverse video.
pub fn segmented(
    s: &mut Screen,
    x: i32,
    y: i32,
    options: &[(&str, &str)],
    selected: Option<usize>,
    focused: Option<usize>,
    name: Option<&str>,
    disabled: bool,
) -> i32 {
    let under = s.bg_at(x, y);
    let (lc, rc) = if s.round { ROUND } else { HALF };
    let track = if s.is16() { None } else { s.tok(sunk(s), under) };
    let raised = if s.is16() { None } else { s.tok(if dark(s) { Tok::KeyTop } else { Tok::Surface }, track) };
    let texts: Vec<String> =
        options.iter().map(|(l, i)| if i.is_empty() { (*l).to_owned() } else { format!("{} {l}", nf(s, i)) }).collect();
    let w = segmented_width(options);
    if s.rich {
        let line = s.tok(Tok::LineSoft, track);
        pill_shape(s, x, y, w, TRACK_ROWS, track, line);
    } else if track.is_some() {
        s.put(x, y, lc, track, Bg::Set(under), Attrs::NONE);
        s.fill(x + 1, y, w - 2, 1, track);
        s.put(x + w - 1, y, rc, track, Bg::Set(under), Attrs::NONE);
    }
    let mut ring: Option<(i32, i32)> = None;
    let mut cx = x + 1;
    for (i, t) in texts.iter().enumerate() {
        let sw = width(t) + 4;
        let on = selected == Some(i);
        if on && s.rich {
            pill_shape(s, cx, y, sw, SEGMENT_ROWS, raised, None);
            let fg = s.tok(Tok::Fg, raised);
            s.put(cx + 2, y, t, fg, Bg::Keep, Attrs::NONE);
        } else if on {
            if s.is16() {
                s.put(cx + 2, y, t, None, Bg::Keep, Attrs::REVERSE);
            } else {
                s.put(cx, y, lc, raised, Bg::Set(track), Attrs::NONE);
                s.fill(cx + 1, y, sw - 2, 1, raised);
                s.put(cx + sw - 1, y, rc, raised, Bg::Set(track), Attrs::NONE);
                let fg = s.tok(Tok::Fg, raised);
                s.put(cx + 2, y, t, fg, Bg::Keep, Attrs::NONE);
            }
        } else {
            let fg = if s.is16() {
                ansi(7)
            } else if disabled {
                s.fgc(Tok::FgDisabled, None)
            } else {
                s.fgc(Tok::FgMuted, track)
            };
            s.put(cx + 2, y, t, fg, Bg::Keep, Attrs::NONE);
        }
        if s.rich && !options[i].1.is_empty() {
            let fg = if on { s.tok(Tok::Fg, raised) } else { s.fgc(Tok::FgMuted, track) };
            icon_at(s, cx + 2, y, options[i].1, fg);
        }
        if focused == Some(i) {
            ring = Some((cx + 1, cx + sw - 2));
        }
        cx += sw;
    }
    if let Some((x0, x1)) = ring {
        if s.rich {
            ring_shape(s, x0 - 1, x1 + 1, y, SEGMENT_ROWS);
        } else {
            ring_around(s, x0, x1, y);
        }
    }
    if let Some(n) = name {
        s.region(n, x, y, w, 1);
    }
    w
}

/// The columns a segmented control takes: each segment its text and four cells, the track's two caps.
pub fn segmented_width(options: &[(&str, &str)]) -> i32 {
    2 + options.iter().map(|(l, i)| 4 + width(l) + if i.is_empty() { 0 } else { width(i) + 1 }).sum::<i32>()
}

// ---------- fields ----------

/// A text field or text area: a rounded outline with the label in its top border, `rows` text rows inside.
/// Focused: outline and label in the focus-ring colour. Returns its height (rows + 2).
#[derive(Clone, Debug, Default)]
pub struct FieldView<'a> {
    pub value: &'a str,
    pub placeholder: &'a str,
    pub label: &'a str,
    pub focused: bool,
    pub cursor: bool,
    /// Rows of text (1 for a field); 0 means 1.
    pub rows: i32,
    /// Where the cursor sits as (row, column) inside the text; `None` puts it after the text.
    pub caret: Option<(i32, i32)>,
    /// The first text row shown (a text area scrolled to its caret).
    pub top: i32,
    /// The rich mode: a one-row field's height in rows where there is room around it (0: one row).
    pub rich_rows: f32,
}

/// A field's text wrapped at `w` columns: each line's text and the char offset it starts at. Newlines start new
/// lines; spaces where a line breaks are dropped. Always at least one line.
pub fn wrap_field(value: &str, w: i32) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    let mut base = 0usize;
    for para in value.split('\n') {
        let chars: Vec<char> = para.chars().collect();
        let mut line: Option<(usize, usize)> = None;
        let mut i = 0;
        let mut pushed = false;
        while i < chars.len() {
            if chars[i] == ' ' {
                i += 1;
                continue;
            }
            let start = i;
            while i < chars.len() && chars[i] != ' ' {
                i += 1;
            }
            match line {
                None => line = Some((start, i)),
                Some((ls, le)) => {
                    let span: String = chars[ls..i].iter().collect();
                    if width(&span) > w {
                        out.push((chars[ls..le].iter().collect(), base + ls));
                        pushed = true;
                        line = Some((start, i));
                    } else {
                        line = Some((ls, i));
                    }
                }
            }
        }
        match line {
            Some((ls, le)) => out.push((chars[ls..le].iter().collect(), base + ls)),
            None if !pushed => out.push((String::new(), base)),
            None => {}
        }
        base += chars.len() + 1;
    }
    out
}

/// The (row, column) of char offset `caret` in [`wrap_field`]'s lines.
pub fn caret_at(lines: &[(String, usize)], caret: usize) -> (i32, i32) {
    let row = lines.iter().rposition(|(_, start)| *start <= caret).unwrap_or(0);
    let (text, start) = &lines[row];
    let n = (caret - start).min(text.chars().count());
    (row as i32, width(&text.chars().take(n).collect::<String>()))
}

pub fn field(s: &mut Screen, x: i32, y: i32, w: i32, f: &FieldView, name: Option<&str>) -> i32 {
    let rows = f.rows.max(1);
    let top = i32::from(!f.label.is_empty());
    let h = top + if rows == 1 { 1 } else { rows + 2 };
    let fy = y + top;
    if !f.label.is_empty() {
        let c = if f.focused { s.fgc(Tok::FocusRing, None) } else { s.fgc(Tok::Fg, None) };
        s.put(x, y, f.label, c, Bg::Keep, Attrs::BOLD);
    }
    let under = s.bg_at(x, fy);
    let ring = s.fgc(Tok::FocusRing, None);
    let mut fill = None;
    if s.is16() {
        if rows == 1 {
            let c = if f.focused { ring } else { ansi(8) };
            s.put(x, fy, "▕", c, Bg::Keep, Attrs::NONE);
            s.put(x + w - 1, fy, "▏", c, Bg::Keep, Attrs::NONE);
        } else {
            card(s, x, fy, w, rows, None, None, if f.focused { ring } else { None }, None);
        }
    } else {
        // sunken: the inset black in dark; in light, white on the card's grey, the field grey on white
        let tok = if dark(s) {
            Tok::Inset
        } else if near(
            match under {
                Some(Color::Rgb(c)) => c,
                _ => s.base,
            },
            Tok::Surface.value(Scheme::Light).rgb,
        ) {
            Tok::Field
        } else {
            Tok::Surface
        };
        let tok = if s.rich { sunk(s) } else { tok };
        fill = s.tok(tok, under);
        let edge = if f.focused { ring } else { fill };
        if s.rich {
            let line = if f.focused { ring } else { s.tok(Tok::LineSoft, fill) };
            if rows == 1 {
                pill_shape(s, x, fy, w, if f.rich_rows > 0.0 { f.rich_rows } else { 1.0 }, fill, line);
            } else {
                block(s, x, fy, w, rows + 2, fill, line, 10.0);
            }
        } else if rows == 1 {
            let (lc, rc) = if s.round { ROUND } else { HALF };
            s.put(x, fy, lc, edge, Bg::Set(under), Attrs::NONE);
            s.fill(x + 1, fy, w - 2, 1, fill);
            s.put(x + w - 1, fy, rc, edge, Bg::Set(under), Attrs::NONE);
        } else {
            let n = (w - 2).max(0) as usize;
            s.put(x, fy, &format!("▗{}▖", "▄".repeat(n)), edge, Bg::Set(under), Attrs::NONE);
            s.fill(x, fy + 1, w, rows, fill);
            s.put(x, fy + rows + 1, &format!("▝{}▘", "▀".repeat(n)), edge, Bg::Set(under), Attrs::NONE);
        }
    }
    let cur = cursor(s);
    let (tx, ty, tw) = (x + 2, if rows == 1 { fy } else { fy + 1 }, w - 4);
    if !f.value.is_empty() {
        let all = wrap_field(f.value, tw);
        let top = f.top.clamp(0, (all.len() as i32 - rows).max(0));
        let lines: Vec<&String> = all.iter().skip(top as usize).take(rows as usize).map(|(l, _)| l).collect();
        let c = s.fgc(Tok::Fg, fill);
        for (r, line) in lines.iter().enumerate() {
            s.put(tx, ty + r as i32, line, c, Bg::Keep, Attrs::NONE);
        }
        if f.cursor {
            let (row, col) = f.caret.unwrap_or((all.len() as i32 - 1, width(all.last().map_or("", |l| &l.0))));
            let (cx, cy) = (tx + col, ty + row - top);
            let ch = s.cell(cx, cy).map_or(' ', |c| c.ch);
            if ch == ' ' {
                s.put(cx, cy, " ", None, Bg::Set(cur), Attrs::NONE);
            } else {
                s.put(cx, cy, &ch.to_string(), c, Bg::Keep, Attrs::REVERSE);
            }
        }
    } else {
        if f.cursor {
            s.put(tx, ty, " ", None, Bg::Set(cur), Attrs::NONE);
        }
        let c = s.fgc(Tok::FgSubtle, fill);
        s.put(tx + i32::from(f.cursor), ty, f.placeholder, c, Bg::Keep, Attrs::NONE);
    }
    if let Some(n) = name {
        s.region(n, x, y, w, h);
    }
    h
}

/// A file drop zone in a terminal: a dashed outline that takes a pasted or dropped path.
pub fn file_drop(
    s: &mut Screen,
    x: i32,
    y: i32,
    w: i32,
    title: &str,
    hint: &str,
    focused: bool,
    name: Option<&str>,
) -> i32 {
    // board f10: inside the dashed outline the icon, the title and the hint, centred, from the first row; the hint
    // wraps; seven rows at least. ⌘V lives in the key bar.
    let lines = wrap_plain(hint, (w - 8).max(1));
    let h = (lines.len() as i32 + 3).max(5);
    let col = if focused { s.fgc(Tok::FocusRing, None) } else { s.fgc(Tok::LineStrong, None) };
    let mid = x + w.div_euclid(2);
    let c = s.fgc(Tok::FgMuted, None);
    if s.rich {
        // a dashed rounded outline, 12 px corners, half a row in
        if let Some(line) = rgb(col) {
            s.chrome.push(Shape::Rect {
                x: x as f32,
                y: y as f32 + 0.5,
                w: w as f32,
                h: (h + 1) as f32,
                r: 12.0,
                fill: None,
                line: Some(line),
                line_w: 1.0,
                line_alpha: 1.0,
                dash: true,
            });
        }
        icon_at(s, mid - 1, y + 1, UPLOAD.0, c);
    } else {
        let dash = "┄".repeat((w - 2).max(0) as usize);
        s.put(x, y, &format!("╭{dash}╮"), col, Bg::Keep, Attrs::NONE);
        for i in 0..h {
            s.put(x, y + 1 + i, "┆", col, Bg::Keep, Attrs::NONE);
            s.put(x + w - 1, y + 1 + i, "┆", col, Bg::Keep, Attrs::NONE);
        }
        s.put(x, y + h + 1, &format!("╰{dash}╯"), col, Bg::Keep, Attrs::NONE);
        s.put(mid - 1, y + 1, if s.nerd { UPLOAD.0 } else { UPLOAD.1 }, c, Bg::Keep, Attrs::NONE);
    }
    let c = s.fgc(Tok::Fg, None);
    s.put(mid - width(title).div_euclid(2), y + 2, title, c, Bg::Keep, Attrs::BOLD);
    let c = s.fgc(Tok::FgMuted, None);
    for (i, line) in lines.iter().enumerate() {
        s.put(mid - width(line).div_euclid(2), y + 3 + i as i32, line, c, Bg::Keep, Attrs::NONE);
    }
    s.region(name.unwrap_or("drop"), x, y, w, h + 2);
    h + 2
}

// ---------- callouts and code ----------

/// A tinted callout: the tint with quadrant-notched corners (▗▄▖ above, ▝▀▘ below), the tone's icon, the title in
/// the tone's text colour, then the text. 16 colours: a rounded outline in the tone's colour.
pub fn inline_alert(s: &mut Screen, x: i32, y: i32, w: i32, tone: Tone, title: &str, text: &str, icon: &str) -> i32 {
    let tl = wrap_runs(&md_runs(text), w - 7);
    let h = 1 + tl.len() as i32;
    let under = s.bg_at(x, y);
    let (tint, tfg) = tone.toks();
    if s.is16() {
        card(s, x, y, w, h, None, None, tone.solid().ansi().map(Color::Ansi), None);
    } else if s.rich {
        // the tint with 10 px corners and the web's line in the tone at low alpha (board f8)
        let f = s.tok(tint, under);
        let line = rgb(s.tok(tone.solid(), None));
        s.chrome.push(Shape::Rect {
            x: x as f32,
            y: y as f32 + 0.5,
            w: w as f32,
            h: (h + 1) as f32,
            r: 10.0,
            fill: rgb(f),
            line,
            line_w: 1.0,
            line_alpha: 0.35,
            dash: false,
        });
        s.mark(x, y, w, h + 2, f);
    } else {
        let f = s.tok(tint, under);
        let mid = |c: &str| c.repeat((w - 2).max(0) as usize);
        s.put(x, y, &format!("▗{}▖", mid("▄")), f, Bg::Set(under), Attrs::NONE);
        s.fill(x, y + 1, w, h, f);
        let b = s.bg_at(x, y + h + 1);
        s.put(x, y + h + 1, &format!("▝{}▘", mid("▀")), f, Bg::Set(b), Attrs::NONE);
    }
    // the icon, the title and the text all in the tone's text colour, as board f8
    let c = s.fgc(tfg, None);
    icon_at(s, x + 2, y + 1, icon, c);
    s.put(x + 4, y + 1, title, c, Bg::Keep, Attrs::BOLD);
    for (i, line) in tl.iter().enumerate() {
        let t: String = line.iter().map(|(t, k)| if *k == Run::Code { format!("`{t}`") } else { t.clone() }).collect();
        md(s, x + 4, y + 2 + i as i32, w - 7, &t, tfg, false, false);
    }
    s.region("alert", x, y, w, h + 2);
    h + 2
}

/// Rows an inline alert takes.
pub fn inline_alert_rows(w: i32, text: &str) -> i32 {
    wrap_runs(&md_runs(text), w - 7).len() as i32 + 3
}

/// A token's kind in a shell line of a code block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeTok {
    Cmd,
    Arg,
    Flag,
    Str,
    Plain,
}

/// A code block: a rounded outline; a header row (caps label, language, Copy), a hairline, then the code.
pub fn code_block(
    s: &mut Screen,
    x: i32,
    y: i32,
    w: i32,
    label: &str,
    lang: &str,
    lines: &[Vec<(String, CodeTok)>],
    copy_state: KeyState,
) -> i32 {
    let n = lines.len() as i32;
    let h = 2 + n;
    let code_bg = if s.is16() {
        outline(s, x, y, w, h, Some("code"));
        let c = s.fgc(Tok::Line, None);
        s.put(x, y + 2, &format!("├{}┤", "─".repeat((w - 2).max(0) as usize)), c, Bg::Keep, Attrs::NONE);
        None
    } else if s.rich {
        // board f7's rich column: the panel with 12 px corners, the code area a square band from its header's foot
        // to its bottom
        let under = s.bg_at(x, y);
        let panel = s.tok(if dark(s) { Tok::Panel } else { Tok::Canvas }, under);
        let code_bg = s.tok(if dark(s) { sunk(s) } else { Tok::Surface }, panel);
        block(s, x, y, w, n + 4, panel, None, 12.0);
        // the code band: square under the header, round at the panel's bottom corners
        let (top, bottom) = (y as f32 + 2.0, (y + n) as f32 + 3.5);
        rect_shape(s, x as f32, top, w as f32, (bottom - top - 1.0).max(0.0), 0.0, code_bg, None);
        rect_shape(s, x as f32, (bottom - 1.5).max(top), w as f32, (bottom - top).min(1.5), 12.0, code_bg, None);
        s.mark(x, y + 2, w, n + 1, code_bg);
        s.region("code", x, y, w, h + 2);
        code_bg
    } else {
        // a notched panel; the code on a darker area below the header, as HorizonUI's CodeBlock
        let under = s.bg_at(x, y);
        let panel = s.tok(if dark(s) { Tok::Panel } else { Tok::Surface }, under);
        let code_bg = s.tok(if dark(s) { Tok::Inset } else { Tok::Surface }, panel);
        let m = (w - 2).max(0) as usize;
        s.put(x, y, &format!("▗{}▖", "▄".repeat(m)), panel, Bg::Set(under), Attrs::NONE);
        s.fill(x, y + 1, w, 1, panel);
        s.put(x, y + 2, &"▄".repeat(w.max(0) as usize), code_bg, Bg::Set(panel), Attrs::NONE);
        s.fill(x, y + 3, w, n, code_bg);
        s.put(x, y + 3 + n, &format!("▝{}▘", "▀".repeat(m)), code_bg, Bg::Set(under), Attrs::NONE);
        s.region("code", x, y, w, h + 2);
        code_bg
    };
    caps(s, x + 2, y + 1, if lang.is_empty() { label } else { lang }, Tok::FgSubtle);
    // Copy as the web draws it: its icon and the word, no key around them
    let c = s.fgc(Tok::FgMuted, None);
    icon_at(s, x + w - 8, y + 1, "◫", c);
    s.put(x + w - 6, y + 1, "Copy", c, Bg::Keep, Attrs::NONE);
    if copy_state == KeyState::Focused {
        ring_around(s, x + w - 8, x + w - 3, y + 1);
    }
    s.region("copy", x + w - 8, y + 1, 6, 1);
    for (i, line) in lines.iter().enumerate() {
        let text: String = line.iter().map(|(t, _)| t.as_str()).collect();
        let c = s.fgc(Tok::Fg, code_bg);
        s.put(x + 2, y + 3 + i as i32, &text, c, Bg::Keep, Attrs::NONE);
    }
    h + 2
}

// ---------- pane chrome (the renderer's own, not A2UI) ----------

/// The bottom row: keys as keycaps and what they do, `right` aligned to the right edge.
pub fn keybar(s: &mut Screen, y: i32, keys: &[(&str, &str)], right: &[(&str, &str)]) {
    let panel = s.bgc(Tok::Panel, None);
    let w = s.w;
    s.put(0, y, &" ".repeat(w.max(0) as usize), None, Bg::Set(panel), Attrs::NONE);
    let cap = if s.is16() { None } else { s.tok(if dark(s) { Tok::KeyTop } else { Tok::Well }, panel) };
    let draw = |s: &mut Screen, mut cx: i32, items: &[(&str, &str)], gap: usize| {
        for (k, what) in items {
            cx += if s.is16() {
                pill(s, cx, y, &[span(*k, ansi(15), Attrs::NONE)], ansi(8), false, false, None, false)
            } else {
                let fg = s.tok(Tok::Fg, cap);
                pill(s, cx, y, &[span(*k, fg, Attrs::NONE)], cap, false, false, None, false)
            };
            let c = s.fgc(Tok::FgSubtle, panel);
            cx += s.put(cx, y, &format!(" {what}{}", " ".repeat(gap)), c, Bg::Keep, Attrs::NONE);
        }
    };
    let rw: i32 = right.iter().map(|(k, what)| width(k) + 2 + width(what) + 4).sum();
    // The left keys must end before the right ones start: three spaces between them, two when that is too wide,
    // then the last ones are dropped. Never overlapped.
    let span_of = |items: &[(&str, &str)], gap: i32| -> i32 {
        items.iter().map(|(k, what)| width(k) + 2 + 1 + width(what)).sum::<i32>()
            + gap * (items.len() as i32 - 1).max(0)
    };
    let mut fit: Vec<(&str, &str)> = keys.to_vec();
    let mut gap = 3;
    while !fit.is_empty() && 1 + span_of(&fit, gap) >= w - rw {
        if gap == 3 {
            gap = 2;
        } else {
            fit.pop();
        }
    }
    draw(s, 1, &fit, gap as usize);
    draw(s, w - rw, right, 3);
    s.region("keys", 0, y, w, 1);
}

/// bluedoc's feed header as one row: title, counts, and who listens with a live dot.
pub fn header(s: &mut Screen, y: i32, x: i32, w: i32, title: &str, counts: &str, agent: &str, listening: bool) -> i32 {
    let c = s.fgc(Tok::Fg, None);
    s.put(x, y, title, c, Bg::Keep, Attrs::BOLD);
    let cx = x + width(title) + 2;
    let c = s.fgc(Tok::FgMuted, None);
    s.put(cx, y, counts, c, Bg::Keep, Attrs::NONE);
    let right = if listening { format!("{agent} is listening") } else { format!("{agent} isn't listening") };
    let rx = x + w - width(&right) - 2;
    let c = s.fgc(if listening { Tok::Live } else { Tok::FgDisabled }, None);
    s.put(rx, y, "●", c, Bg::Keep, Attrs::NONE);
    let c = s.fgc(Tok::FgSubtle, None);
    s.put(rx + 2, y, &right, c, Bg::Keep, Attrs::NONE);
    s.region("feed-header", x, y, w, 1);
    1
}

/// The quoted sentence a card answers, in italic subtle text.
pub fn anchor(s: &mut Screen, x: i32, y: i32, text: &str) -> i32 {
    let w = s.w - x - 2;
    md(s, x, y, w, &format!("“{text}”"), Tok::FgSubtle, false, true);
    1
}

/// What a card head draws flush right of its title (a badge, typically): called with the head's right edge.
pub type RightBadge<'a> = &'a dyn Fn(&mut Screen, i32, i32);

/// A card's head (fidelity board f1): the title in bold, a badge flush right (`right`: the drawing and its
/// width), the description in muted under it. The kind and the time live in the eyebrow.
pub fn card_head(
    s: &mut Screen,
    x: i32,
    y: i32,
    w: i32,
    title: &str,
    desc: &str,
    right: Option<(RightBadge, i32)>,
) -> i32 {
    let room = w - right.as_ref().map_or(0, |(_, bw)| bw + 2);
    let tl = md(s, x, y, room, title, Tok::Fg, true, false);
    if let Some((b, _)) = right {
        b(s, x + w, y);
    }
    let dl = if desc.is_empty() { 0 } else { md(s, x, y + tl, w, desc, Tok::FgMuted, false, false) };
    tl + dl
}

/// Rows `card_head` takes, with a right badge `badge_w` wide (0: none).
pub fn card_head_rows(w: i32, title: &str, desc: &str, badge_w: i32) -> i32 {
    let room = w - if badge_w > 0 { badge_w + 2 } else { 0 };
    md_rows(title, room) + if desc.is_empty() { 0 } else { md_rows(desc, w) }
}

/// A card whose height is its body's: the body runs once on a scratch grid to measure, then for real. One padding
/// row above and below, three columns each side; `ring`: the body's last row holds keys, so a row for their focus
/// ring comes before the padding (board f1). `body(screen, x, y, w)` returns the row after it.
pub fn framed(
    s: &mut Screen,
    x: i32,
    y: i32,
    w: i32,
    name: &str,
    ring: bool,
    body: &dyn Fn(&mut Screen, i32, i32, i32) -> i32,
) -> i32 {
    let mut scratch = s.scratch(s.w, 200);
    let h = body(&mut scratch, x + 3, 2, w - 6) - 2 + i32::from(ring);
    card_frame(s, x, y, w, h + 2, Some(name));
    body(s, x + 3, y + 2, w - 6);
    h + 4
}

/// An answered card folded to one row: ✓, its title, the answer as a success pill, kind and time.
pub fn collapsed(
    s: &mut Screen,
    x: i32,
    y: i32,
    w: i32,
    title: &str,
    answer: &str,
    kind: &str,
    when: &str,
    name: &str,
) -> i32 {
    card_frame(s, x, y, w, 1, Some(name));
    let c = s.fgc(Tok::Success, None);
    if s.rich {
        icon_at(s, x + 3, y + 1, "✓", c);
    } else {
        s.put(x + 3, y + 1, nf(s, "✓"), c, Bg::Keep, Attrs::BOLD);
    }
    let c = s.fgc(Tok::Fg, None);
    let cx = x + 5 + s.put(x + 5, y + 1, title, c, Bg::Keep, Attrs::BOLD) + 2;
    badge(s, cx, y + 1, answer, Tone::Success, "✓", Some(&format!("{name}-answer")));
    caps(s, x + w - width(kind) - width(when) - 6, y + 1, &format!("{kind} · {when}"), Tok::FgSubtle);
    3
}

/// bluedoc's compose surface: its text area, then Send and Open in browser, and a note on the right.
pub fn composer(s: &mut Screen, x: i32, y: i32, w: i32, agent: &str, note: &str, focused: bool) -> i32 {
    let placeholder = format!("Message {agent}");
    let f = FieldView { placeholder: &placeholder, focused, cursor: focused, ..Default::default() };
    field(s, x + 1, y, w - 2, &f, Some("composer"));
    let mut cx = x + 1;
    cx += key(s, cx, y + 2, "Send", KeyVariant::Primary, KeyState::Default, "➜", Some("send")) + 2;
    key(s, cx, y + 2, "Open in browser", KeyVariant::Ghost, KeyState::Default, "⊕", Some("browser"));
    if !note.is_empty() {
        let c = s.fgc(Tok::FgSubtle, None);
        s.put(x + w - width(note) - 1, y + 2, note, c, Bg::Keep, Attrs::NONE);
    }
    3
}

// ---------- Question ----------

/// One option of a Question.
#[derive(Clone, Debug, Default)]
pub struct QOption {
    pub id: String,
    pub label: String,
    pub recommended: bool,
    pub description: String,
    pub pros: Vec<String>,
    pub cons: Vec<String>,
    pub effort: String,
    /// Columns kept free at the row's right end, before ▾ (an ask marker's room).
    pub reserve: i32,
}

/// What HorizonUI's Question shows: head, options, Other, Tell me more, the status line and the answer key.
#[derive(Clone, Debug)]
pub struct QuestionView {
    pub title: String,
    pub description: String,
    pub options: Vec<QOption>,
    /// Picked option ids ("other", "more" included).
    pub value: Vec<String>,
    /// The focused part: an option id, "other", "more" or "key".
    pub focus: Option<String>,
    /// The option whose details are open.
    pub open: Option<String>,
    pub allow_other: bool,
    pub allow_more: bool,
    pub other_text: String,
    /// Tell me more's own text (`moreText`), when the question has one: a field opens under the Tell me more row
    /// while it is the pick. `None`: no field, as before.
    pub more_text: Option<String>,
    /// The Tell me more field's placeholder (`morePlaceholder`).
    pub more_placeholder: String,
    pub multiple: bool,
    pub status_line: String,
    pub key_label: String,
    /// Draw the answer key (false when the host draws its own).
    pub show_key: bool,
    /// The rich mode: option rows as tall as HorizonUI's (two rows between options, the hairline between them).
    pub rich: bool,
}

impl Default for QuestionView {
    fn default() -> Self {
        QuestionView {
            title: String::new(),
            description: String::new(),
            options: Vec::new(),
            value: Vec::new(),
            focus: None,
            open: None,
            allow_other: true,
            allow_more: true,
            other_text: String::new(),
            more_text: None,
            more_placeholder: String::new(),
            multiple: false,
            status_line: "1 picked · not sent yet".into(),
            key_label: "Send answer".into(),
            show_key: true,
            rich: false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum QRow {
    /// The hairline row between two options (or where a tinted run ends in half rows).
    Sep,
    Opt,
    Desc,
    Panel,
    Foot,
    Other,
    /// The row under Other, inside the group.
    Gap,
}

fn py_prefix(s: &str, end: i32) -> String {
    let n = s.chars().count() as i32;
    let end = if end < 0 { (n + end).max(0) } else { end.min(n) };
    s.chars().take(end as usize).collect()
}

impl QuestionView {
    fn rows(&self, w: i32) -> Vec<(QRow, Option<usize>, i32, bool)> {
        let (half, pw) = gains_costs(w);
        let picked = |id: &str| self.value.iter().any(|v| v == id);
        let sep = if self.rich { 2 } else { 1 };
        let mut rows = Vec::new();
        for (i, o) in self.options.iter().enumerate() {
            let tinted = picked(&o.id);
            if i > 0 {
                rows.push((QRow::Sep, None, sep, false));
            }
            rows.push((QRow::Opt, Some(i), 1, tinted));
            if self.open.as_deref() == Some(o.id.as_str()) {
                if !o.description.is_empty() {
                    rows.push((QRow::Desc, Some(i), md_rows(&o.description, w - 7), tinted));
                }
                if !o.pros.is_empty() || !o.cons.is_empty() {
                    let n = [(&o.pros, half - 5), (&o.cons, pw - half - 4)]
                        .iter()
                        .map(|(list, col)| list.iter().map(|t| wrap_plain(t, *col).len() as i32).sum::<i32>())
                        .max()
                        .unwrap_or(0);
                    rows.push((QRow::Panel, Some(i), n + 3, tinted));
                }
                if !o.effort.is_empty() {
                    rows.push((QRow::Foot, Some(i), 1, tinted));
                }
            }
        }
        if self.allow_other {
            if !rows.is_empty() {
                rows.push((QRow::Sep, None, sep, false));
            }
            rows.push((QRow::Other, None, 1, picked("other")));
            rows.push((QRow::Gap, None, 1, false));
        }
        rows
    }

    /// Rows the question takes at width `w`: the head, a row, the group (its rows and two notched rows), then
    /// Tell me more (a rounded row, or picked with a field: a box) and the status line three rows on.
    pub fn height(&self, w: i32) -> i32 {
        let body: i32 = self.rows(w).iter().map(|r| r.2).sum();
        let head = card_head_rows(w, &self.title, &self.description, 0);
        let more = if !self.allow_more {
            2
        } else if self.more_open() {
            self.more_field_h(w) + 7
        } else {
            5
        };
        head + 1 + body + 2 + more
    }

    /// The Tell me more field's height: one row, or its rows in a notched block.
    fn more_field_h(&self, w: i32) -> i32 {
        let r = self.more_rows(w);
        if r == 1 { 1 } else { r + 2 }
    }

    /// Rows of Tell me more's field: its text wrapped, 1 to 4.
    fn more_rows(&self, w: i32) -> i32 {
        let text = self.more_text.as_deref().unwrap_or_default();
        (wrap_field(text, w - 8).len() as i32).clamp(1, 4)
    }

    /// Tell me more is the pick and the question has a field for it.
    pub fn more_open(&self) -> bool {
        self.allow_more && self.more_text.is_some() && self.value.iter().any(|v| v == "more")
    }
}

/// The rich mode's tint behind picked rows, from row position `a` to `b` (fractions: it reaches the hairlines and
/// the group's edges), a pixel inside the group's line, rounded (12 px) where it meets the group's top or bottom;
/// the whole rows inside it marked with the tint.
#[allow(clippy::too_many_arguments)]
fn tint_band(s: &mut Screen, x: i32, w: i32, (a, b): (f32, f32), top: bool, bottom: bool, tint: Option<Color>) {
    let (fx, fw) = (x as f32 + 0.12, w as f32 - 0.24);
    match (top, bottom) {
        (false, false) => rect_shape(s, fx, a, fw, b - a, 0.0, tint, None),
        (true, true) => rect_shape(s, fx, a, fw, b - a, 12.0, tint, None),
        // one rounded end: a rounded rect for it and a square one over the rest
        (true, false) => {
            rect_shape(s, fx, a, fw, (b - a).min(2.0), 12.0, tint, None);
            rect_shape(s, fx, a + 1.0, fw, b - a - 1.0, 0.0, tint, None);
        }
        (false, true) => {
            rect_shape(s, fx, a, fw, b - a - 1.0, 0.0, tint, None);
            rect_shape(s, fx, (b - 2.0).max(a), fw, (b - a).min(2.0), 12.0, tint, None);
        }
    }
    let (y0, y1) = (a.ceil() as i32, b.floor() as i32);
    s.mark(x, y0, w, y1 - y0, tint);
}

/// The gains/costs panel's columns at question width `w`: the first column's width, the panel's.
fn gains_costs(w: i32) -> (i32, i32) {
    let pw = w - 6;
    (pw.div_euclid(2), pw)
}

/// HorizonUI's Question, cell for cell as fidelity boards f0, f2 and f2b draw it. The head; the options as a
/// notched group with a hairline between rows, the picked rows in the accent tint (its half rows ending the run);
/// a radio at +2 and the label at +5; ✶ Recommended; the open row's description and gains and costs in a sunken
/// panel; Other with a one-row field and a row under it. Then Tell me more as a rounded row (or, picked with a
/// field, a box holding the row and its field), and three rows on the status line and the send key. Returns its
/// height.
pub fn question(s: &mut Screen, x: i32, y: i32, w: i32, q: &QuestionView) -> i32 {
    let picked = |id: &str| q.value.iter().any(|v| v == id);
    let focus = q.focus.as_deref();
    let open = q.open.as_deref();
    let (half, pw) = gains_costs(w);
    let rows = q.rows(w);
    let body_h: i32 = rows.iter().map(|r| r.2).sum();
    let total = q.height(w);
    let head = card_head(s, x, y, w, &q.title, &q.description, None);
    let cy = y + head + 1;
    let under = s.bg_at(x, cy);
    // the group: notched rows above and below and its fill between; in the rich mode a rounded block with a line,
    // on the web's white in light
    let group = if s.rich && !dark(s) { Tok::Raised } else { Tok::Surface };
    let fill = if s.is16() { None } else { s.tok(group, under) };
    let tint = if s.is16() { None } else { s.tok(Tok::AccentTint, fill) };
    s.region("options", x, cy, w, body_h + 2);
    let n = (w - 2).max(0) as usize;
    let group_line = if s.rich { s.tok(Tok::Line, fill) } else { None };
    let tints: Vec<bool> = rows.iter().map(|r| r.3).collect();
    // the rich mode: each option's extent, hairline to hairline (or the group's edge), for its focus ring and hover
    let mut extents: Vec<Option<(f32, f32)>> = vec![None; rows.len()];
    if s.rich {
        // HorizonUI's option rows: 12 px above and below each row's text (1.4 rows from its middle to the hairline
        // or the group's edge); the hairlines sit between the two rows that part options
        let mut starts = Vec::with_capacity(rows.len());
        let mut ry = cy + 1;
        for r in &rows {
            starts.push(ry);
            ry += r.2;
        }
        let texts: Vec<i32> =
            rows.iter().zip(&starts).filter(|(r, _)| matches!(r.0, QRow::Opt | QRow::Other)).map(|(_, y)| *y).collect();
        let (first, last) = (texts.first().copied().unwrap_or(cy + 1), texts.last().copied().unwrap_or(cy + 1));
        let (top, bottom) = (first as f32 + 0.5 - 1.4, last as f32 + 0.5 + 1.4);
        rect_shape(s, x as f32, top, w as f32, bottom - top, 12.0, fill, group_line);
        s.mark(x, cy, w, body_h + 2, fill);
        // the picked rows' tint, from the hairline (or the group's edge) above to the one below
        let mut run: Option<usize> = None;
        for k in 0..=rows.len() {
            let tinted = rows
                .get(k)
                .is_some_and(|r| r.3 || (r.0 == QRow::Sep && k > 0 && tints[k - 1] && tints.get(k + 1) == Some(&true)));
            match (tinted, run) {
                (true, None) => run = Some(k),
                (false, Some(a)) => {
                    let at_top = starts[a] == first;
                    let at_bottom = rows.get(k).is_none_or(|r| r.0 != QRow::Sep);
                    let y0 = if at_top { top } else { starts[a] as f32 - 1.0 };
                    let y1 = if at_bottom { bottom } else { starts[k] as f32 + 1.0 };
                    tint_band(s, x, w, (y0, y1), at_top, at_bottom, tint);
                    run = None;
                }
                _ => {}
            }
        }
        for (k, r) in rows.iter().enumerate() {
            if r.0 != QRow::Opt {
                continue;
            }
            let end =
                (k + 1..rows.len()).find(|&j| matches!(rows[j].0, QRow::Sep | QRow::Opt | QRow::Other | QRow::Gap));
            let y0 = if starts[k] == first { top } else { starts[k] as f32 - 1.0 };
            let y1 = match end {
                Some(j) if rows[j].0 == QRow::Sep => starts[j] as f32 + 1.0,
                _ => bottom,
            };
            extents[k] = Some((y0, y1));
        }
    } else {
        block(s, x, cy, w, body_h + 2, fill, group_line, 12.0);
    }
    // where a tinted run meets a hairline row, the group's top or its bottom, the tint ends in half rows
    let edge = |s: &mut Screen, yy: i32, above: bool, below: bool, top: bool, bottom: bool| -> bool {
        if s.rich {
            return false;
        }
        let Some(t) = tint else { return false };
        if above && below {
            s.fill(x, yy, w, 1, Some(t));
        } else if below {
            let (row, bg) =
                if top { (format!("▗{}▖", "▄".repeat(n)), under) } else { ("▄".repeat(n + 2), fill) };
            s.put(x, yy, &row, Some(t), Bg::Set(bg), Attrs::NONE);
        } else if above {
            let (row, bg) =
                if bottom { (format!("▝{}▘", "▀".repeat(n)), under) } else { ("▀".repeat(n + 2), fill) };
            s.put(x, yy, &row, Some(t), Bg::Set(bg), Attrs::NONE);
        } else {
            return false;
        }
        true
    };
    let arcs = |s: &mut Screen, yy: i32, extent: Option<(f32, f32)>| {
        let ring = s.fgc(Tok::FocusRing, None);
        if s.rich {
            // the focus ring around the whole row, hairline to hairline, inside the group
            let (y0, y1) = extent.unwrap_or((yy as f32 - 0.4, yy as f32 + 1.4));
            if let Some(c) = rgb(ring) {
                s.chrome.push(Shape::Rect {
                    x: x as f32 + 0.15,
                    y: y0 + 0.12,
                    w: w as f32 - 0.3,
                    h: y1 - y0 - 0.24,
                    r: 8.0,
                    fill: None,
                    line: Some(c),
                    line_w: 2.0,
                    line_alpha: 1.0,
                    dash: false,
                });
            }
            return;
        }
        let (l, r) = if s.round { ARCS } else { ("▕", "▏") };
        s.put(x, yy, l, ring, Bg::Keep, Attrs::NONE);
        s.put(x + w - 1, yy, r, ring, Bg::Keep, Attrs::NONE);
    };
    edge(s, cy, false, tints.first().copied().unwrap_or(false), true, false);
    let mut ry = cy + 1;
    for (k, &(kind, oi, h, tinted)) in rows.iter().enumerate() {
        if kind == QRow::Sep {
            let above = k > 0 && tints[k - 1];
            let below = tints.get(k + 1).copied().unwrap_or(false);
            // the rich mode draws the hairline between every two options, tinted or not, at the boundary of the two
            // rows that part them
            if s.rich {
                let c = s.fgc(Tok::LineSoft, fill);
                if let Some(color) = rgb(c) {
                    s.chrome.push(Shape::Line { x: (x + 1) as f32, y: ry as f32 + 0.5, w: (w - 2) as f32, color });
                }
            } else if !edge(s, ry, above, below, false, false) {
                hline(s, x + 1, ry, w - 2, Tok::LineSoft, "─");
            }
            ry += h;
            continue;
        }
        if tinted && tint.is_some() && !s.rich {
            s.fill(x, ry, w, h, tint);
        }
        let o = oi.map(|i| &q.options[i]);
        match (kind, o) {
            (QRow::Opt, Some(o)) => {
                let on = picked(&o.id);
                let is_open = open == Some(o.id.as_str());
                let yours = is_open && on && !q.multiple;
                if focus == Some(o.id.as_str()) {
                    if !s.is16() && !on {
                        let c = s.tok(Tok::Hover2, fill);
                        if let (true, Some((y0, y1))) = (s.rich, extents[k]) {
                            rect_shape(s, x as f32 + 0.12, y0, w as f32 - 0.24, y1 - y0, 10.0, c, None);
                            s.mark(x, ry, w, 1, c);
                        } else {
                            s.fill(x, ry, w, 1, c);
                        }
                    }
                    arcs(s, ry, extents[k]);
                }
                radio(s, x + 2, ry, on);
                // what stays free on the right: the chevron, "Your pick" on the open pick, and `reserve` (an ask
                // marker)
                let right = x + w - 3 - if yours { 11 } else { 0 } - o.reserve;
                let room = right - 2 - (x + 5);
                let label =
                    if width(&o.label) <= room { o.label.clone() } else { py_prefix(&o.label, room - 1) + "…" };
                let c = s.fgc(Tok::Fg, None);
                let a = if s.rich { Attrs::BOLD } else { Attrs::NONE };
                let mut cx = x + 5 + s.put(x + 5, ry, &label, c, Bg::Keep, a);
                if o.recommended && cx + 2 < right - 2 {
                    let c = s.fgc(Tok::Ai1, None);
                    icon_at(s, cx + 2, ry, "✶", c);
                    cx += 3;
                    if cx + 1 + 11 < right - 2 {
                        cx += 1 + grad(s, cx + 1, ry, "Recommended", Attrs::NONE);
                    }
                }
                if !o.description.is_empty() && !is_open && right - 2 - (cx + 2) > 4 {
                    let room = right - 2 - (cx + 2);
                    let d = &o.description;
                    let d = if width(d) <= room { d.clone() } else { py_prefix(d, room - 1) + "…" };
                    let c = s.fgc(Tok::FgMuted, None);
                    s.put(cx + 2, ry, &d, c, Bg::Keep, Attrs::NONE);
                }
                if yours {
                    let c = s.fgc(Tok::FgMuted, None);
                    s.put(x + w - 14, ry, "Your pick", c, Bg::Keep, Attrs::NONE);
                }
                let c = s.fgc(Tok::FgMuted, None);
                icon_at(s, x + w - 3, ry, if is_open { "▴" } else { "▾" }, c);
                s.region(&format!("option-{}", o.id), x + 1, ry, w - 2, 1);
            }
            (QRow::Desc, Some(o)) => {
                md(s, x + 5, ry, w - 7, &o.description, Tok::Fg, false, false);
            }
            (QRow::Panel, Some(o)) => {
                let px = x + 4;
                if s.is16() {
                    outline(s, px, ry, pw, h - 2, Some("gains-costs"));
                } else {
                    let pu = s.bg_at(px, ry);
                    let pf = s.tok(if dark(s) { Tok::Inset } else { Tok::Surface }, pu);
                    block(s, px, ry, pw, h, pf, None, 10.0);
                    s.region("gains-costs", px, ry, pw, h);
                }
                let cols = [
                    (&o.pros, "Gains", "✓", Tok::SuccessFg, half - 5),
                    (&o.cons, "Costs", "—", Tok::Fg, pw - half - 4),
                ];
                for (c, (list, label, mark, mtok, col)) in cols.into_iter().enumerate() {
                    let cx = px + 2 + c as i32 * half;
                    caps(s, cx, ry + 1, label, Tok::FgSubtle);
                    let mut ly = ry + 2;
                    for t in list {
                        let mc = s.fgc(mtok, None);
                        icon_at(s, cx, ly, mark, mc);
                        for line in wrap_plain(t, col) {
                            let fc = s.fgc(Tok::Fg, None);
                            s.put(cx + 2, ly, &line, fc, Bg::Keep, Attrs::NONE);
                            ly += 1;
                        }
                    }
                }
            }
            (QRow::Foot, Some(o)) => {
                md(s, x + 5, ry, w - 7, &o.effort, Tok::FgSubtle, false, false);
            }
            (QRow::Other, _) => {
                radio(s, x + 2, ry, picked("other"));
                let c = s.fgc(Tok::Fg, None);
                let a = if s.rich { Attrs::BOLD } else { Attrs::NONE };
                s.put(x + 5, ry, "Other", c, Bg::Keep, a);
                let f = FieldView {
                    value: &q.other_text,
                    placeholder: "Your own answer",
                    focused: focus == Some("other"),
                    cursor: focus == Some("other"),
                    // HorizonUI's 36 px field, in the room the taller rows leave
                    rich_rows: 2.0,
                    ..Default::default()
                };
                field(s, x + 12, ry, w - 14, &f, Some("other"));
            }
            _ => {}
        }
        ry += h;
    }
    edge(s, ry, tints.last().copied().unwrap_or(false), false, false, true);
    ry = cy + body_h + 2;
    // the explanation shortens, then drops, so the row ends inside the question
    let room = w - 23;
    let mut note = "None of these yet: the agent answers before you pick.".to_owned();
    if width(&note) > room {
        note = if room >= 12 { py_prefix(&note, room - 1) + "…" } else { String::new() };
    }
    let more_row = |s: &mut Screen, ry: i32, on: bool| {
        radio(s, x + 2, ry, on);
        let c = s.fgc(Tok::FgMuted, None);
        icon_at(s, x + 5, ry, "⋯", c);
        let c = s.fgc(Tok::Fg, None);
        s.put(x + 7, ry, "Tell me more", c, Bg::Keep, Attrs::BOLD);
        let c = s.fgc(Tok::FgMuted, None);
        s.put(x + 21, ry, &note, c, Bg::Keep, Attrs::NONE);
        s.region("tell-me-more", x + 1, ry, w - 2, 1);
    };
    if q.more_open() {
        // picked: its row and its field in one box
        let fh = q.more_field_h(w);
        let bu = s.bg_at(x, ry);
        let bf = if s.is16() { None } else { s.tok(Tok::Surface, bu) };
        let line = if s.rich { s.tok(Tok::Line, bf) } else { None };
        block(s, x, ry, w, fh + 5, bf, line, 12.0);
        if focus == Some("more") {
            arcs(s, ry + 1, None);
        }
        more_row(s, ry + 1, true);
        let editing = focus == Some("moretext");
        let rows = q.more_rows(w);
        let f = FieldView {
            value: q.more_text.as_deref().unwrap_or_default(),
            placeholder: &q.more_placeholder,
            focused: editing,
            cursor: editing,
            rows,
            top: rows,
            rich_rows: 2.0,
            ..Default::default()
        };
        field(s, x + 2, ry + 3, w - 4, &f, Some("more-field"));
        ry += fh + 6;
    } else if q.allow_more {
        ry += 1;
        // a rounded row: arcs at its ends, ▁ above and ▔ below; in the rich mode a pill's outline
        let line = s.fgc(if focus == Some("more") { Tok::FocusRing } else { Tok::Line }, None);
        if s.rich {
            pill_shape(s, x, ry, w, KEY_ROWS, None, line);
        } else {
            let (l, r) = if s.round { ARCS } else { ("▕", "▏") };
            s.put(x, ry, l, line, Bg::Keep, Attrs::NONE);
            s.put(x + w - 1, ry, r, line, Bg::Keep, Attrs::NONE);
            s.put(x + 1, ry - 1, &"▁".repeat(n), line, Bg::Keep, Attrs::NONE);
            s.put(x + 1, ry + 1, &"▔".repeat(n), line, Bg::Keep, Attrs::NONE);
        }
        more_row(s, ry, picked("more"));
        ry += 3;
    } else {
        ry += 1;
    }
    // the send key takes at most half the row (a long submitLabel ends in …); the status line ends before it
    let label = if width(&q.key_label) > w / 2 - 4 {
        py_prefix(&q.key_label, (w / 2 - 5).max(1)) + "…"
    } else {
        q.key_label.clone()
    };
    let room = if q.show_key { w - width(&label) - 4 - 2 } else { w };
    let status =
        if width(&q.status_line) <= room { q.status_line.clone() } else { py_prefix(&q.status_line, room - 1) + "…" };
    let c = s.fgc(Tok::FgMuted, None);
    s.put(x, ry, &status, c, Bg::Keep, Attrs::NONE);
    if q.show_key {
        let state = if focus == Some("key") { KeyState::Focused } else { KeyState::Default };
        key(s, x + w - width(&label) - 4, ry, &label, KeyVariant::Primary, state, "", Some("answer"));
    }
    total
}

// ---------- point and ask ----------

/// The ask field, opened on an element: a popover (overlay fill, outline in focus-ring), the element's label in
/// the top border, one line of text, the keys in the bottom border.
pub fn ask_box(s: &mut Screen, x: i32, y: i32, w: i32, about: &str, text: &str, caret: Option<i32>, name: &str) -> i32 {
    let ring = s.fgc(Tok::FocusRing, None);
    let fill = if s.is16() { None } else { Some(Tok::Overlay) };
    card(s, x, y, w, 1, fill, None, ring, None);
    s.put(x + 2, y, &format!(" Ask about {about} "), ring, Bg::Keep, Attrs::NONE);
    let hint = " Enter asks · Esc cancels ";
    let c = s.fgc(Tok::FgSubtle, None);
    s.put(x + w - width(hint) - 2, y + 2, hint, c, Bg::Keep, Attrs::NONE);
    let over = s.bg_at(x + 1, y + 1);
    let cur = cursor(s);
    if !text.is_empty() {
        let c = s.fgc(Tok::Fg, over);
        s.put(x + 2, y + 1, text, c, Bg::Keep, Attrs::NONE);
        let col = caret.unwrap_or(width(text));
        let ch = s.cell(x + 2 + col, y + 1).map_or(' ', |c| c.ch);
        if col >= width(text) || ch == ' ' {
            s.put(x + 2 + col, y + 1, " ", None, Bg::Set(cur), Attrs::NONE);
        } else {
            s.put(x + 2 + col, y + 1, &ch.to_string(), c, Bg::Keep, Attrs::REVERSE);
        }
    } else {
        s.put(x + 2, y + 1, " ", None, Bg::Set(cur), Attrs::NONE);
        let c = s.fgc(Tok::FgSubtle, over);
        s.put(x + 3, y + 1, "What do you want to know about it?", c, Bg::Keep, Attrs::NONE);
    }
    s.region(name, x, y, w, 3);
    3
}

/// Where an asked element's question stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AskState {
    Asked,
    Sent,
    Answered,
}

/// The marker an asked element keeps until the agent answers.
pub fn ask_mark(s: &mut Screen, x: i32, y: i32, state: AskState, name: Option<&str>) -> i32 {
    let (tone, icon, label) = match state {
        AskState::Asked => (Tone::Accent, "?", "asked"),
        AskState::Sent => (Tone::Neutral, "?", "sent"),
        AskState::Answered => (Tone::Success, "✓", "answered"),
    };
    badge(s, x, y, label, tone, icon, name)
}

/// Width of an ask marker.
pub fn ask_mark_width(state: AskState) -> i32 {
    match state {
        AskState::Asked => 9,
        AskState::Sent => 8,
        AskState::Answered => 12,
    }
}

/// The text of a line of runs (re-exported for callers measuring wrapped text).
pub fn joined(line: &crate::text::Line) -> String {
    line_text(line)
}
