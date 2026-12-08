//! The rich mode's chrome: the shapes a widget draws as pixels (fills, rounded corners, lines, rings, radios,
//! icons) instead of cells, recorded in cell coordinates while the words stay terminal text. A frame's shapes
//! become one SVG at the terminal's cell size, as the fidelity boards' rich columns are drawn, and resvg renders it,
//! so the pixels line up with the text.

use std::fmt::Write as _;
use std::hash::{Hash, Hasher};

use crate::color::Rgb;
use crate::lucide;

/// One shape. Positions and sizes in cells (fractions allowed); radii and line widths in pixels at a 17 px row
/// (the boards' row), scaled to the terminal's.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// A rounded rectangle: a fill, and a line inside its edge (`line_w` px, `line_alpha` opacity, dashed 4 3).
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        fill: Option<Rgb>,
        line: Option<Rgb>,
        line_w: f32,
        line_alpha: f32,
        dash: bool,
    },
    /// A circle centred in cell (x, y) the way the boards centre an icon: `r` px, a fill and a 1 px line.
    Circle { x: f32, y: f32, r: f32, fill: Option<Rgb>, line: Option<Rgb> },
    /// A 1 px hairline through the middle of row `y`, `w` cells from `x`.
    Line { x: f32, y: f32, w: f32, color: Rgb },
    /// A Lucide icon (by name) in cell (x, y): 13 px at a 17 px row, stroked in `color`.
    Icon { x: f32, y: f32, name: &'static str, color: Rgb },
}

impl Shape {
    /// A plain rounded rectangle with a fill and a 1 px line.
    pub fn rect(x: f32, y: f32, w: f32, h: f32, r: f32, fill: Option<Rgb>, line: Option<Rgb>) -> Shape {
        Shape::Rect { x, y, w, h, r, fill, line, line_w: 1.0, line_alpha: 1.0, dash: false }
    }
}

/// The boards' row height: lengths given in pixels are at this row and scale with the terminal's.
const BOARD_ROW: f32 = 17.0;
/// The boards' column width.
const BOARD_COL: f32 = 7.8;

fn hex(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2)
}

/// The shapes as one SVG `cols` x `rows` cells of `cell` pixels.
pub fn svg(shapes: &[Shape], cols: i32, rows: i32, cell: (u32, u32)) -> String {
    let (cw, ch) = (cell.0 as f32, cell.1 as f32);
    let k = ch / BOARD_ROW;
    let (w, h) = (cols.max(1) as f32 * cw, rows.max(1) as f32 * ch);
    let mut out = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">"#);
    // where the boards centre an icon or a radio in its cell: half a column and two pixels in
    let centre_x = |x: f32| x * cw + cw / 2.0 + 2.0 * cw / BOARD_COL;
    for s in shapes {
        match *s {
            Shape::Rect { x, y, w, h, r, fill, line, line_w, line_alpha, dash } => {
                let (mut px, mut py, mut pw, mut ph) = (x * cw, y * ch, w * cw, h * ch);
                let sw = line_w * k;
                if line.is_some() {
                    // the line inside the edge
                    (px, py, pw, ph) = (px + sw / 2.0, py + sw / 2.0, pw - sw, ph - sw);
                }
                let _ = write!(
                    out,
                    r#"<rect x="{px:.2}" y="{py:.2}" width="{:.2}" height="{:.2}" rx="{:.2}" fill="{}""#,
                    pw.max(0.0),
                    ph.max(0.0),
                    r * k,
                    fill.map_or("none".into(), hex)
                );
                if let Some(c) = line {
                    let _ = write!(out, r#" stroke="{}" stroke-width="{sw:.2}""#, hex(c));
                    if line_alpha < 1.0 {
                        let _ = write!(out, r#" stroke-opacity="{line_alpha}""#);
                    }
                    if dash {
                        let _ = write!(out, r#" stroke-dasharray="{:.2} {:.2}""#, 4.0 * k, 3.0 * k);
                    }
                }
                out.push_str("/>");
            }
            Shape::Circle { x, y, r, fill, line } => {
                let _ = write!(
                    out,
                    r#"<circle cx="{:.2}" cy="{:.2}" r="{:.2}" fill="{}""#,
                    centre_x(x),
                    y * ch + ch / 2.0,
                    r * k,
                    fill.map_or("none".into(), hex)
                );
                if let Some(c) = line {
                    let _ = write!(out, r#" stroke="{}" stroke-width="{k:.2}""#, hex(c));
                }
                out.push_str("/>");
            }
            Shape::Line { x, y, w, color } => {
                let _ = write!(
                    out,
                    r#"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="1" fill="{}"/>"#,
                    x * cw,
                    (y * ch + ch / 2.0).floor(),
                    w * cw,
                    hex(color)
                );
            }
            Shape::Icon { x, y, name, color } => {
                let Some(body) = lucide::icon(name) else { continue };
                let size = 13.0 * k;
                let (px, py) = (centre_x(x) - size / 2.0, y * ch + (ch - size) / 2.0);
                let _ = write!(
                    out,
                    r#"<g transform="translate({px:.2} {py:.2}) scale({:.4})" fill="none" stroke="{}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{body}</g>"#,
                    size / 24.0,
                    hex(color)
                );
            }
        }
    }
    out.push_str("</svg>");
    out
}

/// A fingerprint of a picture: the same SVG needs no new PNG.
pub fn fingerprint(svg: &str) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    svg.hash(&mut h);
    h.finish()
}

/// Renders an SVG from [`svg`] to pixels.
pub fn draw(svg: &str) -> Option<tiny_skia::Pixmap> {
    let (opt, resolvers) = (resvg::usvg::Options::default(), resvg::usvg::Resolvers::default());
    let tree = resvg::usvg::Tree::from_str(svg, &opt, &resolvers).ok()?;
    let size = tree.size().to_int_size();
    let mut pm = tiny_skia::Pixmap::new(size.width(), size.height())?;
    resvg::render(&tree, tiny_skia::Transform::identity(), &mut pm.as_mut());
    Some(pm)
}

/// Renders an SVG from [`svg`] as a PNG.
pub fn png(svg: &str) -> Option<Vec<u8>> {
    draw(svg)?.encode_png().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL: (u32, u32) = (8, 16);
    const FILL: Rgb = Rgb(0x1c, 0x1c, 0x1f);
    const LINE: Rgb = Rgb(0x2e, 0x2e, 0x33);

    fn px(pm: &tiny_skia::Pixmap, x: u32, y: u32) -> [u8; 4] {
        let c = pm.pixel(x, y).unwrap().demultiply();
        [c.red(), c.green(), c.blue(), c.alpha()]
    }

    fn render(shapes: &[Shape], cols: i32, rows: i32) -> tiny_skia::Pixmap {
        draw(&svg(shapes, cols, rows, CELL)).unwrap()
    }

    #[test]
    fn a_card_is_its_fill_its_line_and_round_corners() {
        let pm = render(&[Shape::rect(0.0, 0.5, 10.0, 3.0, 14.0, Some(FILL), Some(LINE))], 10, 4);
        assert_eq!((pm.width(), pm.height()), (80, 64));
        assert_eq!(px(&pm, 40, 4)[3], 0, "the half row above the card stays clear");
        assert_eq!(px(&pm, 40, 30), [0x1c, 0x1c, 0x1f, 255], "the fill");
        assert_eq!(px(&pm, 0, 8)[3], 0, "the corner is cut round");
        let edge = px(&pm, 0, 30);
        assert!(edge[3] > 200 && edge[0] > 0x24, "the line on the left edge: {edge:?}");
    }

    #[test]
    fn a_dashed_line_has_gaps() {
        let line = Rgb(200, 200, 200);
        let s = Shape::Rect {
            x: 0.0,
            y: 0.5,
            w: 20.0,
            h: 3.0,
            r: 12.0,
            fill: None,
            line: Some(line),
            line_w: 1.0,
            line_alpha: 1.0,
            dash: true,
        };
        let pm = render(&[s], 20, 4);
        let top: Vec<u8> = (30..130).map(|x| px(&pm, x, 8)[3]).collect();
        assert!(top.iter().any(|a| *a > 200) && top.iter().any(|a| *a < 30), "dashes and gaps along the top");
        assert_eq!(px(&pm, 80, 30)[3], 0, "no fill inside");
    }

    #[test]
    fn a_hairline_is_one_pixel_through_the_rows_middle() {
        let pm = render(&[Shape::Line { x: 1.0, y: 1.0, w: 3.0, color: LINE }], 5, 3);
        assert_eq!(px(&pm, 12, 24), [0x2e, 0x2e, 0x33, 255]);
        assert_eq!(px(&pm, 12, 23)[3], 0);
        assert_eq!(px(&pm, 12, 25)[3], 0);
        assert_eq!(px(&pm, 4, 24)[3], 0, "it starts at its column");
    }

    #[test]
    fn a_picked_radio_is_a_disc_with_a_dot() {
        let ink = Rgb(240, 240, 240);
        let dot = Rgb(10, 10, 10);
        let shapes = [
            Shape::Circle { x: 1.0, y: 0.0, r: 7.0, fill: Some(ink), line: None },
            Shape::Circle { x: 1.0, y: 0.0, r: 2.6, fill: Some(dot), line: None },
        ];
        let pm = render(&shapes, 4, 1);
        // the centre: half a column and two pixels into cell 1, the row's middle
        let (cx, cy) = (8 + 4 + 2, 8);
        assert_eq!(px(&pm, cx, cy), [10, 10, 10, 255], "the dot");
        assert_eq!(px(&pm, cx + 4, cy), [240, 240, 240, 255], "the disc around it");
        assert_eq!(px(&pm, cx + 9, cy)[3], 0, "nothing past its radius");
    }

    #[test]
    fn an_icon_is_stroked_in_its_colour_inside_its_box() {
        let red = Rgb(220, 40, 40);
        let pm = render(&[Shape::Icon { x: 1.0, y: 0.0, name: "check", color: red }], 4, 1);
        let mut inked = 0;
        for y in 0..16 {
            for x in 0..32 {
                let p = px(&pm, x, y);
                // a 1 px stroke at a 16 px row: most of it is anti-aliased
                if p[3] > 60 {
                    inked += 1;
                    assert!((6..=22).contains(&x), "inside the icon's box: ({x},{y})");
                    // anti-aliased edges round by a level or two when un-premultiplied
                    let near = |a: u8, b: u8| a.abs_diff(b) <= 4;
                    assert!(near(p[0], 220) && near(p[1], 40) && near(p[2], 40), "its colour: {p:?}");
                }
            }
        }
        assert!(inked > 10, "the check is drawn: {inked} px");
        assert!(
            svg(&[Shape::Icon { x: 0.0, y: 0.0, name: "no-such-icon", color: red }], 1, 1, CELL).ends_with("></svg>")
        );
    }

    #[test]
    fn herdr_apps_9x20_cells_scale_the_picture() {
        // a card two rows down, a hairline through row 3, at Herdr.app's 9x20 px cells
        let shapes = [
            Shape::rect(1.0, 0.5, 4.0, 2.0, 14.0, Some(FILL), None),
            Shape::Line { x: 1.0, y: 3.0, w: 4.0, color: LINE },
        ];
        let pm = draw(&svg(&shapes, 6, 4, (9, 20))).unwrap();
        assert_eq!((pm.width(), pm.height()), (54, 80));
        assert_eq!(px(&pm, 27, 30), [0x1c, 0x1c, 0x1f, 255], "the fill inside cells 1..5, rows 0.5..2.5");
        assert_eq!(px(&pm, 27, 5)[3], 0, "above the card's top half row");
        assert_eq!(px(&pm, 20, 70), [0x2e, 0x2e, 0x33, 255], "the hairline through row 3's middle");
        assert_eq!(px(&pm, 20, 69)[3], 0);
    }

    #[test]
    fn the_same_svg_has_the_same_fingerprint() {
        let a = svg(&[Shape::rect(0.0, 0.0, 4.0, 2.0, 6.0, Some(Rgb(1, 2, 3)), None)], 4, 2, CELL);
        let b = svg(&[Shape::rect(0.0, 0.0, 4.0, 2.0, 6.0, Some(Rgb(1, 2, 4)), None)], 4, 2, CELL);
        let c = svg(&[Shape::rect(0.0, 0.0, 4.0, 2.0, 6.0, Some(Rgb(1, 2, 3)), None)], 4, 2, (8, 17));
        assert_eq!(fingerprint(&a), fingerprint(&a.clone()));
        assert_ne!(fingerprint(&a), fingerprint(&b));
        assert_ne!(fingerprint(&a), fingerprint(&c), "another cell size");
    }

    #[test]
    fn the_png_decodes_to_the_picture() {
        let s = svg(&[Shape::rect(1.0, 1.0, 2.0, 1.0, 0.0, Some(Rgb(9, 8, 7)), None)], 4, 3, CELL);
        let back = tiny_skia::Pixmap::decode_png(&png(&s).unwrap()).unwrap();
        assert_eq!((back.width(), back.height()), (32, 48));
        assert_eq!(px(&back, 12, 20), [9, 8, 7, 255]);
    }
}
