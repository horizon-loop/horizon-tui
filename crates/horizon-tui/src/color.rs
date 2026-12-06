//! Colours in a terminal: sRGB values, the three depths a pane draws at, compositing, and xterm-256 quantising.

/// An sRGB colour, 8 bits per channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }

    pub fn from_hex(hex: &str) -> Option<Rgb> {
        let h = hex.strip_prefix('#')?;
        if h.len() != 6 {
            return None;
        }
        let ch = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
        Some(Rgb(ch(0)?, ch(2)?, ch(4)?))
    }

    /// Relative luminance (WCAG), 0 black to 1 white.
    pub fn luminance(self) -> f64 {
        0.2126 * lin(self.0) + 0.7152 * lin(self.1) + 0.0722 * lin(self.2)
    }
}

/// Light or dark: which half of every token a pane takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scheme {
    Dark,
    Light,
}

/// How many colours the terminal draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Depth {
    /// 24-bit colour: token colours as they are.
    TrueColor,
    /// xterm-256: every colour moves to the nearest entry 16-255 when it is written.
    Ansi256,
    /// The 16 ANSI colours: tokens take their roles (`Tok::ansi`), fills drop.
    Ansi16,
}

/// A colour a cell holds: an sRGB value, or one of the 16 ANSI colours (the terminal's palette decides it).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Color {
    Rgb(Rgb),
    Ansi(u8),
}

/// Tango, the palette the design screens show 16-colour panes in; a terminal draws its own palette instead.
pub const TANGO: [Rgb; 16] = [
    Rgb(0x2e, 0x34, 0x36),
    Rgb(0xcc, 0x00, 0x00),
    Rgb(0x4e, 0x9a, 0x06),
    Rgb(0xc4, 0xa0, 0x00),
    Rgb(0x34, 0x65, 0xa4),
    Rgb(0x75, 0x50, 0x7b),
    Rgb(0x06, 0x98, 0x9a),
    Rgb(0xd3, 0xd7, 0xcf),
    Rgb(0x55, 0x57, 0x53),
    Rgb(0xef, 0x29, 0x29),
    Rgb(0x8a, 0xe2, 0x34),
    Rgb(0xfc, 0xe9, 0x4f),
    Rgb(0x72, 0x9f, 0xcf),
    Rgb(0xad, 0x7f, 0xa8),
    Rgb(0x34, 0xe2, 0xe2),
    Rgb(0xee, 0xee, 0xec),
];

/// `a` over `b` at opacity `t`, as CSS composites in sRGB. Rounds half to even, as the design painter does.
pub fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    let ch = |a: u8, b: u8| (b as f64 + (a as f64 - b as f64) * t).round_ties_even().clamp(0.0, 255.0) as u8;
    Rgb(ch(a.0, b.0), ch(a.1, b.1), ch(a.2, b.2))
}

fn lin(c: u8) -> f64 {
    let c = c as f64 / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// OKLab coordinates of an sRGB colour.
pub fn oklab(c: Rgb) -> [f64; 3] {
    let (r, g, b) = (lin(c.0), lin(c.1), lin(c.2));
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).powf(1.0 / 3.0);
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).powf(1.0 / 3.0);
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).powf(1.0 / 3.0);
    [
        0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
    ]
}

/// The sRGB value of xterm-256 entry `i` (16-255; the first 16 are the terminal's palette).
pub fn xterm_rgb(i: u8) -> Rgb {
    const LV: [u8; 6] = [0, 95, 135, 175, 215, 255];
    match i {
        16..=231 => {
            let n = i - 16;
            Rgb(LV[(n / 36) as usize], LV[(n / 6 % 6) as usize], LV[(n % 6) as usize])
        }
        232..=255 => {
            let v = 8 + 10 * (i - 232);
            Rgb(v, v, v)
        }
        _ => TANGO[i as usize],
    }
}

/// The xterm-256 entry (16-255) nearest to `c` by OKLab distance; ties take the lower index.
pub fn nearest_xterm(c: Rgb) -> u8 {
    let p = oklab(c);
    let mut best = (16u8, f64::INFINITY);
    for i in 16..=255u8 {
        let q = oklab(xterm_rgb(i));
        let d = (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2);
        if d < best.1 {
            best = (i, d);
        }
    }
    best.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mix_rounds_half_to_even_like_the_painter() {
        // 0 + (1 - 0) * 0.5 = 0.5 rounds to 0; 2.5 rounds to 2
        assert_eq!(mix(Rgb(1, 5, 255), Rgb(0, 0, 0), 0.5), Rgb(0, 2, 128));
    }

    #[test]
    fn xterm_quantises_greys_and_cube() {
        assert_eq!(nearest_xterm(Rgb(0, 0, 0)), 16);
        assert_eq!(nearest_xterm(Rgb(255, 255, 255)), 231);
        assert_eq!(nearest_xterm(Rgb(12, 12, 13)), 232);
        assert_eq!(xterm_rgb(196), Rgb(255, 0, 0));
    }
}
