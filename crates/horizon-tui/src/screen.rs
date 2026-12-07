//! The cell grid every widget draws into: one character per cell with a foreground, a background and attributes.
//! Colours come from tokens through [`Screen::tok`]; translucent tokens are flattened over what they sit on.

use unicode_width::UnicodeWidthChar;

use crate::color::{Color, Depth, Rgb, Scheme, TANGO, mix};
use crate::theme::Tok;

/// SGR attributes of a cell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Attrs(u8);

impl Attrs {
    pub const NONE: Attrs = Attrs(0);
    pub const BOLD: Attrs = Attrs(1);
    pub const ITALIC: Attrs = Attrs(2);
    pub const UNDERLINE: Attrs = Attrs(4);
    /// Reverse video: foreground and background swap when the cell is written.
    pub const REVERSE: Attrs = Attrs(8);

    pub const fn with(self, other: Attrs) -> Attrs {
        Attrs(self.0 | other.0)
    }

    pub const fn without(self, other: Attrs) -> Attrs {
        Attrs(self.0 & !other.0)
    }

    pub const fn contains(self, other: Attrs) -> bool {
        self.0 & other.0 == other.0
    }

    /// The attributes as the design painter's golden files spell them: sorted letters of b i r u.
    pub fn letters(self) -> String {
        [(Attrs::BOLD, 'b'), (Attrs::ITALIC, 'i'), (Attrs::REVERSE, 'r'), (Attrs::UNDERLINE, 'u')]
            .into_iter()
            .filter(|(a, _)| self.contains(*a))
            .map(|(_, c)| c)
            .collect()
    }
}

/// One terminal cell. `fg`/`bg` `None` is the terminal's default colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub fg: Option<Color>,
    pub bg: Option<Color>,
    pub attrs: Attrs,
    /// The right half of a wide character drawn in the cell before; it is written as part of that character.
    pub cont: bool,
    /// The rich mode: `bg` is painted by the chrome picture under the cell, so the cell is written with the
    /// terminal's default background (`bg` still gives the colour text on it is mixed over).
    pub pix: bool,
}

impl Cell {
    pub const BLANK: Cell = Cell { ch: ' ', fg: None, bg: None, attrs: Attrs::NONE, cont: false, pix: false };
}

/// Where a background comes from in [`Screen::put`]: kept from the cell, or set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bg {
    Keep,
    Set(Option<Color>),
}

/// A named rectangle on the screen: what a pointer or an ask lands on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Region {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// A `w` x `h` grid of cells drawn at one depth and scheme over the terminal's background.
#[derive(Clone, Debug)]
pub struct Screen {
    pub w: i32,
    pub h: i32,
    pub scheme: Scheme,
    pub depth: Depth,
    /// The terminal's background: what translucent tokens are flattened over where nothing is painted.
    pub base: Rgb,
    /// Pill ends: Powerline round caps when true, half blocks otherwise.
    pub round: bool,
    /// Icons: Material Design glyphs from Symbols Nerd Font when true, Unicode otherwise (`widgets::nf`).
    pub nerd: bool,
    /// The rich mode: widgets record their chrome in `chrome` as pixels instead of drawing it in cells.
    pub rich: bool,
    pub chrome: Vec<crate::chrome::Shape>,
    pub cells: Vec<Cell>,
    pub regions: Vec<Region>,
}

impl Screen {
    pub fn new(w: i32, h: i32, scheme: Scheme, depth: Depth, base: Rgb) -> Screen {
        let (w, h) = (w.max(0), h.max(0));
        Screen {
            w,
            h,
            scheme,
            depth,
            base,
            round: true,
            nerd: false,
            rich: false,
            chrome: Vec::new(),
            cells: vec![Cell::BLANK; (w * h) as usize],
            regions: Vec::new(),
        }
    }

    /// A screen over the scheme's default terminal background: HorizonUI's canvas (dark) or its surface (light).
    pub fn with_default_base(w: i32, h: i32, scheme: Scheme, depth: Depth) -> Screen {
        let base = match scheme {
            Scheme::Dark => Tok::Canvas.value(scheme).rgb,
            Scheme::Light => Tok::Surface.value(scheme).rgb,
        };
        Screen::new(w, h, scheme, depth, base)
    }

    /// An empty screen with the same look, for measuring what a body draws.
    pub fn scratch(&self, w: i32, h: i32) -> Screen {
        let mut s = Screen::new(w, h, self.scheme, self.depth, self.base);
        s.round = self.round;
        s
    }

    pub fn is16(&self) -> bool {
        self.depth == Depth::Ansi16
    }

    fn idx(&self, x: i32, y: i32) -> Option<usize> {
        (0 <= x && x < self.w && 0 <= y && y < self.h).then(|| (y * self.w + x) as usize)
    }

    pub fn cell(&self, x: i32, y: i32) -> Option<&Cell> {
        self.idx(x, y).map(|i| &self.cells[i])
    }

    // ---------- colours ----------

    fn rgb_of(&self, c: Option<Color>) -> Rgb {
        match c {
            Some(Color::Rgb(rgb)) => rgb,
            Some(Color::Ansi(i)) => TANGO[i as usize & 15],
            None => self.base,
        }
    }

    /// The terminal's background colour as a cell colour: `None` at 16 colours, where it is the default.
    pub fn bg0(&self) -> Option<Color> {
        (!self.is16()).then_some(Color::Rgb(self.base))
    }

    /// A token's colour; a translucent one flattened over `over` (the terminal's background when `None`).
    /// `None` at 16 colours.
    pub fn tok(&self, t: Tok, over: Option<Color>) -> Option<Color> {
        if self.is16() {
            return None;
        }
        let v = t.value(self.scheme);
        Some(Color::Rgb(if v.alpha < 1.0 { mix(v.rgb, self.rgb_of(over.or(self.bg0())), v.alpha) } else { v.rgb }))
    }

    /// A token used as text or a line: at 16 colours its ANSI role.
    pub fn fgc(&self, t: Tok, over: Option<Color>) -> Option<Color> {
        if self.is16() {
            return t.ansi().map(Color::Ansi);
        }
        self.tok(t, over)
    }

    /// A token used as a fill: nothing at 16 colours.
    pub fn bgc(&self, t: Tok, over: Option<Color>) -> Option<Color> {
        if self.is16() { None } else { self.tok(t, over) }
    }

    /// `a` over `b` at opacity `t` (both must be sRGB colours; `None` in, `None` out).
    pub fn mix(&self, a: Option<Color>, b: Option<Color>, t: f64) -> Option<Color> {
        match (a, b) {
            (Some(a), Some(b)) => Some(Color::Rgb(mix(self.rgb_of(Some(a)), self.rgb_of(Some(b)), t))),
            _ => None,
        }
    }

    /// The cell's background, or the terminal's own where nothing is painted (`None` at 16 colours).
    pub fn bg_at(&self, x: i32, y: i32) -> Option<Color> {
        self.cell(x, y).and_then(|c| c.bg).or(self.bg0())
    }

    // ---------- drawing ----------

    /// Writes `s` from (x, y); returns the columns it takes. Cells outside the screen are skipped.
    pub fn put(&mut self, x: i32, y: i32, s: &str, fg: Option<Color>, bg: Bg, attrs: Attrs) -> i32 {
        let mut cx = x;
        for ch in s.chars() {
            let cw = ch.width().unwrap_or(0) as i32;
            if cw == 0 {
                continue;
            }
            for k in 0..cw {
                if let Some(i) = self.idx(cx + k, y) {
                    let cell = &mut self.cells[i];
                    cell.ch = if k == 0 { ch } else { ' ' };
                    cell.cont = k > 0;
                    cell.fg = fg;
                    if let Bg::Set(b) = bg {
                        cell.bg = b;
                        cell.pix = false;
                    }
                    cell.attrs = attrs;
                }
            }
            cx += cw;
        }
        cx - x
    }

    /// `put` keeping the background, plain attributes.
    pub fn text(&mut self, x: i32, y: i32, s: &str, fg: Option<Color>) -> i32 {
        self.put(x, y, s, fg, Bg::Keep, Attrs::NONE)
    }

    /// Blanks a rectangle and sets its background.
    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, bg: Option<Color>) {
        for yy in y..y + h {
            for xx in x..x + w {
                if let Some(i) = self.idx(xx, yy) {
                    self.cells[i] = Cell { bg, ..Cell::BLANK };
                }
            }
        }
    }

    /// The rich mode: cells over chrome `bg` drawn as pixels. They take `bg` as their background for what is mixed
    /// over them, and are written with the terminal's default background so the picture shows.
    pub fn mark(&mut self, x: i32, y: i32, w: i32, h: i32, bg: Option<Color>) {
        for yy in y..y + h {
            for xx in x..x + w {
                if let Some(i) = self.idx(xx, yy) {
                    self.cells[i] = Cell { bg, pix: true, ..Cell::BLANK };
                }
            }
        }
    }

    pub fn region(&mut self, name: &str, x: i32, y: i32, w: i32, h: i32) {
        self.regions.push(Region { name: name.to_owned(), x, y, w, h });
    }

    /// The last region drawn with `name`.
    pub fn region_of(&self, name: &str) -> Option<&Region> {
        self.regions.iter().rev().find(|r| r.name == name)
    }

    /// The topmost region under (x, y).
    pub fn region_at(&self, x: i32, y: i32) -> Option<&Region> {
        self.regions.iter().rev().find(|r| r.x <= x && x < r.x + r.w && r.y <= y && y < r.y + r.h)
    }

    /// Copies `src` onto this screen with its top-left at (x, y), cells and regions; `src` rows from `from` on.
    pub fn blit(&mut self, src: &Screen, x: i32, y: i32, from: i32) {
        for sy in from.max(0)..src.h {
            for sx in 0..src.w {
                if let Some(i) = self.idx(x + sx, y + sy - from) {
                    self.cells[i] = src.cells[(sy * src.w + sx) as usize];
                }
            }
        }
        for r in &src.regions {
            self.regions.push(Region { y: r.y + y - from, x: r.x + x, ..r.clone() });
        }
    }

    /// The rows as plain text, for tests and logs.
    pub fn plain(&self) -> String {
        let mut out = String::new();
        for y in 0..self.h {
            for x in 0..self.w {
                let c = &self.cells[(y * self.w + x) as usize];
                if !c.cont {
                    out.push(c.ch);
                }
            }
            out.push('\n');
        }
        out
    }
}

/// Display columns of a string.
pub fn width(s: &str) -> i32 {
    s.chars().map(|c| c.width().unwrap_or(0) as i32).sum()
}
