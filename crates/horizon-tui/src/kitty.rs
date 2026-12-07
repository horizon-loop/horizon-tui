//! The kitty graphics protocol writer for the rich mode: one picture of chrome per card, sent as a PNG once per
//! content, placed under the cell backgrounds and the text, moved as the pane scrolls, deleted when the card goes.
//!
//! Each picture keeps its image id while its key (the card) lives. The writer compares each frame's pictures with
//! the last ones and writes only the difference: new or changed content is sent (a=t), moved or clipped pictures
//! are placed again (a=p with the same placement id replaces the last placement), pictures scrolled out lose their
//! placement but keep their data, and pictures whose card is gone are deleted with their data.

use std::collections::HashMap;
use std::rc::Rc;

/// The z-index of chrome: below the cell backgrounds (under INT32_MIN / 2), so a cell still drawn with a fill
/// shows over the picture, and the picture shows wherever a cell keeps the terminal's default background.
pub const Z_UNDER: i32 = -1_073_741_825;

/// A picture for one frame: `cols` x `rows` cells at (`col`, `row`), showing the picture from its row `src_row`.
/// `rows` 0 means it is scrolled out of the pane.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub key: String,
    /// Changes whenever the PNG does.
    pub hash: u64,
    pub png: Rc<Vec<u8>>,
    pub col: i32,
    pub row: i32,
    pub src_row: i32,
    pub cols: i32,
    pub rows: i32,
    /// The cell size in pixels the picture was drawn at.
    pub cell: (u32, u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Placed {
    col: i32,
    row: i32,
    src_row: i32,
    cols: i32,
    rows: i32,
}

#[derive(Debug)]
struct Image {
    id: u32,
    hash: u64,
    placed: Option<Placed>,
}

/// What the terminal holds: the images sent and where each is placed.
#[derive(Debug, Default)]
pub struct Kitty {
    images: HashMap<String, Image>,
    next: u32,
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64 with padding.
pub fn base64(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n =
            (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        out.push(B64[(n >> 18) as usize & 63] as char);
        out.push(B64[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { B64[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { B64[n as usize & 63] as char } else { '=' });
    }
    out
}

/// Sends a PNG as image `id` (replacing any image with that id), in 4096-byte pieces, quietly (q=2).
pub fn transmit(id: u32, png: &[u8]) -> String {
    let data = base64(png);
    let chunks: Vec<&str> =
        data.as_bytes().chunks(4096).map(|c| std::str::from_utf8(c).unwrap_or_default()).collect::<Vec<_>>();
    let mut out = String::with_capacity(data.len() + chunks.len() * 32);
    for (i, c) in chunks.iter().enumerate() {
        let more = u8::from(i + 1 < chunks.len());
        if i == 0 {
            out.push_str(&format!("\x1b_Ga=t,f=100,i={id},q=2,m={more};{c}\x1b\\"));
        } else {
            out.push_str(&format!("\x1b_Gm={more};{c}\x1b\\"));
        }
    }
    out
}

/// Places image `id` with the cursor at (`col`, `row`) (0-based), showing `rows` cell rows of it from its cell row
/// `src_row`, `cols` cells wide at 1:1; the cursor stays where it was (C=1).
pub fn place(id: u32, col: i32, row: i32, src_row: i32, cols: i32, rows: i32, cell: (u32, u32)) -> String {
    let (cw, ch) = cell;
    format!(
        "\x1b[{};{}H\x1b_Ga=p,i={id},p=1,x=0,y={},w={},h={},c={cols},r={rows},z={Z_UNDER},C=1,q=2\x1b\\",
        row + 1,
        col + 1,
        src_row.max(0) as u32 * ch,
        cols.max(0) as u32 * cw,
        rows.max(0) as u32 * ch,
    )
}

/// Removes image `id`'s placements, keeping its data for a later placement.
pub fn unplace(id: u32) -> String {
    format!("\x1b_Ga=d,d=i,i={id},q=2\x1b\\")
}

/// Deletes image `id` and frees its data.
pub fn delete(id: u32) -> String {
    format!("\x1b_Ga=d,d=I,i={id},q=2\x1b\\")
}

/// Deletes every image this pane placed (on quit).
pub const DELETE_ALL: &str = "\x1b_Ga=d,d=A,q=2\x1b\\";

impl Kitty {
    /// The terminal dropped the placements (a resize clears the screen): every picture is placed again next frame.
    pub fn replace_all(&mut self) {
        for img in self.images.values_mut() {
            img.placed = None;
        }
    }

    /// The sequences that bring the terminal from the last frame's pictures to these, wrapped in a cursor save and
    /// restore; empty when nothing changed.
    pub fn frame(&mut self, pictures: &[Picture]) -> String {
        let mut out = String::new();
        let mut gone: Vec<String> =
            self.images.keys().filter(|k| !pictures.iter().any(|p| &p.key == *k)).cloned().collect();
        gone.sort();
        for k in gone {
            if let Some(img) = self.images.remove(&k) {
                out.push_str(&delete(img.id));
            }
        }
        for p in pictures {
            let img = match self.images.get_mut(&p.key) {
                Some(img) => img,
                None => {
                    self.next += 1;
                    let img = Image { id: self.next, hash: p.hash, placed: None };
                    out.push_str(&transmit(img.id, &p.png));
                    self.images.entry(p.key.clone()).or_insert(img)
                }
            };
            if img.hash != p.hash {
                // the same id: the terminal replaces the image and drops its placements
                img.hash = p.hash;
                img.placed = None;
                out.push_str(&transmit(img.id, &p.png));
            }
            let want = (p.rows > 0 && p.cols > 0).then_some(Placed {
                col: p.col,
                row: p.row,
                src_row: p.src_row,
                cols: p.cols,
                rows: p.rows,
            });
            if want != img.placed {
                match want {
                    Some(w) => out.push_str(&place(img.id, w.col, w.row, w.src_row, w.cols, w.rows, p.cell)),
                    None => out.push_str(&unplace(img.id)),
                }
                img.placed = want;
            }
        }
        if out.is_empty() { out } else { format!("\x1b7{out}\x1b8") }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pic(key: &str, hash: u64, row: i32, src_row: i32, rows: i32) -> Picture {
        Picture {
            key: key.into(),
            hash,
            png: Rc::new(vec![1, 2, 3, 4]),
            col: 2,
            row,
            src_row,
            cols: 10,
            rows,
            cell: (8, 16),
        }
    }

    #[test]
    fn base64_pads() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"M"), "TQ==");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(&[1, 2, 3, 4]), "AQIDBA==");
    }

    #[test]
    fn sequences_are_byte_exact() {
        assert_eq!(transmit(7, &[1, 2, 3, 4]), "\x1b_Ga=t,f=100,i=7,q=2,m=0;AQIDBA==\x1b\\");
        assert_eq!(
            place(7, 2, 5, 1, 10, 3, (8, 16)),
            "\x1b[6;3H\x1b_Ga=p,i=7,p=1,x=0,y=16,w=80,h=48,c=10,r=3,z=-1073741825,C=1,q=2\x1b\\"
        );
        assert_eq!(unplace(7), "\x1b_Ga=d,d=i,i=7,q=2\x1b\\");
        assert_eq!(delete(7), "\x1b_Ga=d,d=I,i=7,q=2\x1b\\");
    }

    #[test]
    fn a_large_png_goes_in_4096_byte_pieces() {
        let t = transmit(1, &vec![0u8; 6000]);
        let pieces: Vec<&str> = t.split("\x1b\\").filter(|s| !s.is_empty()).collect();
        assert_eq!(pieces.len(), 2);
        assert!(pieces[0].starts_with("\x1b_Ga=t,f=100,i=1,q=2,m=1;"));
        assert_eq!(pieces[0].len() - pieces[0].find(';').unwrap() - 1, 4096);
        assert!(pieces[1].starts_with("\x1b_Gm=0;"));
    }

    #[test]
    fn frames_send_only_the_difference() {
        let mut k = Kitty::default();
        let first = k.frame(&[pic("a", 1, 0, 0, 5)]);
        assert_eq!(first, format!("\x1b7{}{}\x1b8", transmit(1, &[1, 2, 3, 4]), place(1, 2, 0, 0, 10, 5, (8, 16))));
        assert_eq!(k.frame(&[pic("a", 1, 0, 0, 5)]), "", "nothing changed");
        // scrolled by 2: the top two rows clip, the placement replaces the last
        assert_eq!(k.frame(&[pic("a", 1, 0, 2, 3)]), format!("\x1b7{}\x1b8", place(1, 2, 0, 2, 10, 3, (8, 16))));
        // new content: sent again under the same id, then placed
        let changed = k.frame(&[pic("a", 2, 0, 2, 3)]);
        assert_eq!(changed, format!("\x1b7{}{}\x1b8", transmit(1, &[1, 2, 3, 4]), place(1, 2, 0, 2, 10, 3, (8, 16))));
        // scrolled out: the placement goes, the data stays; back in: placed without sending
        assert_eq!(k.frame(&[pic("a", 2, 0, 0, 0)]), format!("\x1b7{}\x1b8", unplace(1)));
        assert_eq!(k.frame(&[pic("a", 2, 4, 0, 5)]), format!("\x1b7{}\x1b8", place(1, 2, 4, 0, 10, 5, (8, 16))));
        // a second card gets the next id; the first card's going deletes its image
        let both = k.frame(&[pic("b", 9, 0, 0, 2)]);
        assert_eq!(
            both,
            format!("\x1b7{}{}{}\x1b8", delete(1), transmit(2, &[1, 2, 3, 4]), place(2, 2, 0, 0, 10, 2, (8, 16)))
        );
    }
}
