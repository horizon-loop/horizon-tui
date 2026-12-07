//! The rich mode's chrome: the shapes a widget draws as pixels (fills, rounded corners, lines) instead of cells,
//! recorded in cell coordinates while the words stay terminal text, then rasterised at the terminal's cell size
//! so the pixels line up with the text.

use std::hash::{Hash, Hasher};

use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};

use crate::color::Rgb;

/// One shape, in cells (fractions allowed); lengths that don't scale with the cell (radii, line widths) in pixels.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// A rounded rectangle with an optional fill and an optional 1 px line inside its edge.
    Rect { x: f32, y: f32, w: f32, h: f32, r: f32, fill: Option<Rgb>, line: Option<Rgb> },
}

impl Hash for Shape {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self {
            Shape::Rect { x, y, w, h, r, fill, line } => {
                0u8.hash(state);
                for v in [x, y, w, h, r] {
                    v.to_bits().hash(state);
                }
                fill.map(|c| (c.0, c.1, c.2)).hash(state);
                line.map(|c| (c.0, c.1, c.2)).hash(state);
            }
        }
    }
}

/// A fingerprint of a picture's shapes: the same shapes at the same size need no new picture.
pub fn fingerprint(shapes: &[Shape], cols: i32, rows: i32, cell: (u32, u32)) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (cols, rows, cell).hash(&mut h);
    shapes.hash(&mut h);
    h.finish()
}

fn paint(c: Rgb) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(c.0, c.1, c.2, 255);
    p.anti_alias = true;
    p
}

/// A rounded rectangle path; `r` clamps to half the shorter side.
fn round_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    // the cubic that best follows a quarter circle
    let k = r * 0.552_284_8;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

/// Draws the shapes on a transparent picture `cols` x `rows` cells of `cell` pixels.
pub fn draw(shapes: &[Shape], cols: i32, rows: i32, cell: (u32, u32)) -> Option<Pixmap> {
    let (cw, ch) = (cell.0 as f32, cell.1 as f32);
    let mut pm = Pixmap::new(cols.max(1) as u32 * cell.0, rows.max(1) as u32 * cell.1)?;
    for s in shapes {
        match *s {
            Shape::Rect { x, y, w, h, r, fill, line } => {
                let (px, py, pw, ph) = (x * cw, y * ch, w * cw, h * ch);
                if let Some(c) = fill
                    && let Some(path) = round_rect(px, py, pw, ph, r)
                {
                    pm.fill_path(&path, &paint(c), FillRule::Winding, Transform::identity(), None);
                }
                // the line inside the edge, on whole pixels: a 1 px stroke centred half a pixel in
                if let Some(c) = line
                    && let Some(path) = round_rect(px + 0.5, py + 0.5, pw - 1.0, ph - 1.0, (r - 0.5).max(0.0))
                {
                    let stroke = Stroke { width: 1.0, ..Stroke::default() };
                    pm.stroke_path(&path, &paint(c), &stroke, Transform::identity(), None);
                }
            }
        }
    }
    Some(pm)
}

/// The shapes as a PNG, `cols` x `rows` cells of `cell` pixels.
pub fn png(shapes: &[Shape], cols: i32, rows: i32, cell: (u32, u32)) -> Option<Vec<u8>> {
    draw(shapes, cols, rows, cell)?.encode_png().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn px(pm: &Pixmap, x: u32, y: u32) -> [u8; 4] {
        let c = pm.pixel(x, y).unwrap();
        [c.red(), c.green(), c.blue(), c.alpha()]
    }

    #[test]
    fn a_card_is_its_fill_its_line_and_round_corners() {
        let fill = Rgb(0x1c, 0x1c, 0x1f);
        let line = Rgb(0x2e, 0x2e, 0x33);
        let shapes = [Shape::Rect { x: 0.0, y: 0.5, w: 10.0, h: 3.0, r: 14.0, fill: Some(fill), line: Some(line) }];
        let pm = draw(&shapes, 10, 4, (8, 16)).unwrap();
        assert_eq!((pm.width(), pm.height()), (80, 64));
        assert_eq!(px(&pm, 40, 4), [0, 0, 0, 0], "the half row above the card stays clear");
        assert_eq!(px(&pm, 40, 8), [0x2e, 0x2e, 0x33, 255], "the top line, 1 px, on the card's first pixel row");
        assert_eq!(px(&pm, 40, 30), [0x1c, 0x1c, 0x1f, 255], "the fill");
        assert_eq!(px(&pm, 0, 8)[3], 0, "the corner is cut round");
        assert_eq!(px(&pm, 0, 30), [0x2e, 0x2e, 0x33, 255], "the left line");
    }

    #[test]
    fn the_same_shapes_have_the_same_fingerprint() {
        let a = [Shape::Rect { x: 0.0, y: 0.0, w: 4.0, h: 2.0, r: 6.0, fill: Some(Rgb(1, 2, 3)), line: None }];
        let mut b = a.clone();
        assert_eq!(fingerprint(&a, 4, 2, (8, 16)), fingerprint(&b, 4, 2, (8, 16)));
        assert_ne!(fingerprint(&a, 4, 2, (8, 16)), fingerprint(&a, 4, 2, (8, 17)), "another cell size");
        b[0] = Shape::Rect { x: 0.0, y: 0.0, w: 4.0, h: 2.0, r: 6.0, fill: Some(Rgb(1, 2, 4)), line: None };
        assert_ne!(fingerprint(&a, 4, 2, (8, 16)), fingerprint(&b, 4, 2, (8, 16)));
    }

    #[test]
    fn the_png_decodes_to_the_picture() {
        let shapes = [Shape::Rect { x: 1.0, y: 1.0, w: 2.0, h: 1.0, r: 0.0, fill: Some(Rgb(9, 8, 7)), line: None }];
        let bytes = png(&shapes, 4, 3, (8, 16)).unwrap();
        let back = Pixmap::decode_png(&bytes).unwrap();
        assert_eq!((back.width(), back.height()), (32, 48));
        assert_eq!(px(&back, 12, 20), [9, 8, 7, 255]);
    }
}
