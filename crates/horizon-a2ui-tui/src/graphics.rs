//! Measuring pixel graphics in a pane: which image protocols the terminal (and any multiplexer between) answers, its
//! cell size in pixels, and (`--probe-graphics`) a test image drawn with each protocol for a person to confirm.

use std::fs::OpenOptions;
use std::io::{self, Read, Write};
use std::time::{Duration, Instant};

use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use crossterm::terminal::{disable_raw_mode, enable_raw_mode};

/// What the terminal answered.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answers {
    /// The kitty graphics protocol answered its query (`OK`).
    pub kitty: bool,
    /// iTerm2's inline images: it answered `ReportCellSize`.
    pub iterm2: bool,
    /// Sixel: attribute 4 in the primary device attributes.
    pub sixel: bool,
    /// The cell size in pixels (CSI 16 t), when reported.
    pub cell_px: Option<(u32, u32)>,
    /// The terminal answered the device-attributes query at all (if not, nothing above means anything).
    pub answered: bool,
}

impl Answers {
    pub fn to_json(&self) -> String {
        format!(
            "{{\"answered\":{},\"kitty\":{},\"iterm2\":{},\"sixel\":{},\"cellPx\":{}}}",
            self.answered,
            self.kitty,
            self.iterm2,
            self.sixel,
            self.cell_px.map_or("null".into(), |(w, h)| format!("[{w},{h}]"))
        )
    }
}

/// Parses the terminal's replies to the queries [`query`] sends.
pub fn parse(reply: &str) -> Answers {
    let mut a = Answers {
        kitty: reply.contains("\x1b_Gi=31;OK"),
        iterm2: reply.contains("1337;ReportCellSize="),
        ..Default::default()
    };
    if let Some(i) = reply.find("\x1b[6;") {
        let rest = &reply[i + 4..];
        if let Some(end) = rest.find('t') {
            let mut it = rest[..end].split(';').filter_map(|n| n.parse::<u32>().ok());
            if let (Some(h), Some(w)) = (it.next(), it.next()) {
                a.cell_px = Some((w, h));
            }
        }
    }
    if let Some(i) = reply.find("\x1b[?") {
        let rest = &reply[i + 3..];
        if let Some(end) = rest.find('c') {
            a.answered = true;
            a.sixel = rest[..end].split(';').any(|p| p == "4");
        }
    }
    a
}

/// Waits up to `left` for `fd` to have bytes to read. select(2), not poll(2): macOS's poll answers POLLNVAL for
/// /dev/tty at once, and the read after it would block until the terminal said something.
fn readable(fd: std::os::fd::RawFd, left: Duration) -> bool {
    let mut tv = libc::timeval {
        tv_sec: left.as_secs() as libc::time_t,
        tv_usec: left.subsec_micros().max(1) as libc::suseconds_t,
    };
    // SAFETY: an fd_set zeroed then filled by FD_ZERO/FD_SET for one open descriptor below FD_SETSIZE (checked), and
    // a timeval, both live for the call
    unsafe {
        if fd < 0 || fd as usize >= libc::FD_SETSIZE {
            return false;
        }
        let mut set: libc::fd_set = std::mem::zeroed();
        libc::FD_ZERO(&mut set);
        libc::FD_SET(fd, &mut set);
        libc::select(fd + 1, &mut set, std::ptr::null_mut(), std::ptr::null_mut(), &mut tv) > 0
            && libc::FD_ISSET(fd, &set)
    }
}

/// Asks the terminal on /dev/tty: kitty graphics, iTerm2's cell size, the cell size in pixels, then the device
/// attributes, whose answer every terminal sends and ends the wait. At most `timeout`; waits with select(2), so nothing
/// is left reading /dev/tty afterwards (a reader thread would take the next key).
pub fn query(timeout: Duration) -> io::Result<Answers> {
    use std::os::fd::AsRawFd;
    let mut tty = OpenOptions::new().read(true).write(true).open("/dev/tty")?;
    enable_raw_mode()?;
    let sent = tty.write_all(b"\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\\x1b]1337;ReportCellSize\x07\x1b[16t\x1b[c");
    let start = Instant::now();
    let mut got = Vec::new();
    let mut buf = [0u8; 512];
    while sent.is_ok() {
        let left = timeout.saturating_sub(start.elapsed());
        if left.is_zero() {
            break;
        }
        if !readable(tty.as_raw_fd(), left) {
            break;
        }
        match tty.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => got.extend_from_slice(&buf[..n]),
        }
        let s = String::from_utf8_lossy(&got);
        if s.find("\x1b[?").is_some_and(|i| s[i..].contains('c')) {
            break;
        }
    }
    disable_raw_mode()?;
    sent?;
    Ok(parse(&String::from_utf8_lossy(&got)))
}

// ---------- the test image ----------

const W: u32 = 96;
const H: u32 = 48;

/// A test image: HorizonUI's AI gradient left to right over a dark-to-light ramp top to bottom, with a white ring.
fn pixels() -> Vec<u8> {
    let stops = [(0x8b_u8, 0x7c_u8, 0xf6_u8), (0xc0, 0x84, 0xfc), (0xf4, 0x9e, 0x5c)];
    let mut out = Vec::with_capacity((W * H * 3) as usize);
    for y in 0..H {
        for x in 0..W {
            let t = x as f64 / (W - 1) as f64;
            let (a, b, u) = if t < 0.5 { (stops[0], stops[1], t * 2.0) } else { (stops[1], stops[2], (t - 0.5) * 2.0) };
            let lerp = |p: u8, q: u8| p as f64 + (q as f64 - p as f64) * u;
            let shade = 0.55 + 0.45 * (y as f64 / (H - 1) as f64);
            let (cx, cy) = (x as f64 - W as f64 / 2.0, (y as f64 - H as f64 / 2.0) * 2.0);
            let r = (cx * cx + cy * cy).sqrt();
            let ring = (r - 30.0).abs() < 2.0;
            for c in [lerp(a.0, b.0), lerp(a.1, b.1), lerp(a.2, b.2)] {
                out.push(if ring { 255 } else { (c * shade) as u8 });
            }
        }
    }
    out
}

fn b64(data: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(data)
}

/// The kitty graphics protocol: raw RGB, sent in 4 KB pieces, placed at the cursor.
fn kitty(pix: &[u8]) -> String {
    let data = b64(pix);
    let chunks: Vec<&str> = data.as_bytes().chunks(4096).map(|c| std::str::from_utf8(c).unwrap_or("")).collect();
    let mut s = String::new();
    for (i, c) in chunks.iter().enumerate() {
        let more = u8::from(i + 1 < chunks.len());
        if i == 0 {
            s.push_str(&format!("\x1b_Ga=T,f=24,s={W},v={H},q=2,m={more};{c}\x1b\\"));
        } else {
            s.push_str(&format!("\x1b_Gm={more};{c}\x1b\\"));
        }
    }
    s
}

/// Row and column numbers for kitty's Unicode placeholders, as combining marks (the protocol's own table, first 12).
const DIACRITICS: [char; 12] = [
    '\u{0305}', '\u{030D}', '\u{030E}', '\u{0310}', '\u{0312}', '\u{033D}', '\u{033E}', '\u{033F}', '\u{0346}',
    '\u{034A}', '\u{034B}', '\u{034C}',
];

/// The kitty protocol's Unicode placeholders: the image is sent once as a virtual placement (U=1) of 12x3 cells, then
/// shown by text, U+10EEEE per cell with its row and column, coloured with the image id. Such an image scrolls,
/// clips and redraws as text does: the way a cell renderer would place pictures.
fn kitty_placeholders(pix: &[u8]) -> String {
    let mut s = kitty(pix).replacen("a=T,", "a=T,U=1,i=7,c=12,r=3,", 1);
    for (r, rd) in DIACRITICS.iter().take(3).enumerate() {
        s.push_str("\x1b[38;5;7m");
        for cd in DIACRITICS.iter() {
            s.push('\u{10EEEE}');
            s.push(*rd);
            s.push(*cd);
        }
        s.push_str("\x1b[39m");
        if r < 2 {
            s.push_str("\r\n");
        }
    }
    s
}

/// The picture placed under text (z=-1), then text written over the same cells: the way a rich pane would draw a
/// card's fill, corners and rings in pixels while its words stay terminal text.
fn kitty_under_text(pix: &[u8]) -> String {
    let mut s = kitty(pix).replacen("a=T,", "a=T,C=1,z=-1,", 1);
    s.push_str("\x1b[2C\x1b[1mText over the picture\x1b[22m\r\n  stays text: select it");
    s
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

/// A PNG with stored (uncompressed) deflate blocks: no compression library needed.
fn png(pix: &[u8]) -> Vec<u8> {
    let mut raw = Vec::new();
    for row in pix.chunks((W * 3) as usize) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let mut z = vec![0x78, 0x01];
    for (i, block) in raw.chunks(65535).enumerate() {
        let last = u8::from((i + 1) * 65535 >= raw.len());
        let n = block.len() as u16;
        z.push(last);
        z.extend_from_slice(&n.to_le_bytes());
        z.extend_from_slice(&(!n).to_le_bytes());
        z.extend_from_slice(block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8], data: &[u8]| {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut c = kind.to_vec();
        c.extend_from_slice(data);
        out.extend_from_slice(&c);
        out.extend_from_slice(&crc32(&c).to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&W.to_be_bytes());
    ihdr.extend_from_slice(&H.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    out
}

/// iTerm2's inline image (OSC 1337 File).
fn iterm2(pix: &[u8]) -> String {
    let p = png(pix);
    format!("\x1b]1337;File=inline=1;size={};preserveAspectRatio=1:{}\x07", p.len(), b64(&p))
}

/// Sixel, quantised to 64 colours (4 levels per channel).
fn sixel(pix: &[u8]) -> String {
    let q = |v: u8| (v as u32 * 3 + 127) / 255;
    let idx = |x: u32, y: u32| {
        let i = ((y * W + x) * 3) as usize;
        (q(pix[i]) * 16 + q(pix[i + 1]) * 4 + q(pix[i + 2])) as usize
    };
    let mut s = String::from("\x1bPq");
    s.push_str(&format!("\"1;1;{W};{H}"));
    for c in 0..64u32 {
        let pct = |l: u32| l * 100 / 3;
        s.push_str(&format!("#{c};2;{};{};{}", pct(c / 16), pct(c / 4 % 4), pct(c % 4)));
    }
    for band in 0..H.div_ceil(6) {
        let mut first = true;
        for c in 0..64usize {
            let mut row = String::new();
            let mut any = false;
            for x in 0..W {
                let mut bits = 0u8;
                for k in 0..6 {
                    let y = band * 6 + k;
                    if y < H && idx(x, y) == c {
                        bits |= 1 << k;
                    }
                }
                any |= bits != 0;
                row.push((b'?' + bits) as char);
            }
            if any {
                if !first {
                    s.push('$');
                }
                first = false;
                s.push_str(&format!("#{c}{row}"));
            }
        }
        s.push('-');
    }
    s.push_str("\x1b\\");
    s
}

/// `--probe-graphics`: draws the test image with each protocol in turn and asks whether it shows. Returns JSON.
pub fn interactive() -> io::Result<String> {
    let auto = query(Duration::from_millis(600))?;
    let pix = pixels();
    let mut tty = OpenOptions::new().write(true).open("/dev/tty")?;
    let mut seen = Vec::new();
    for (name, seq) in [
        ("kitty", kitty(&pix)),
        ("kittyPlaceholders", kitty_placeholders(&pix)),
        ("kittyUnderText", kitty_under_text(&pix)),
        ("iterm2", iterm2(&pix)),
        ("sixel", sixel(&pix)),
    ] {
        write!(tty, "\x1b[2J\x1b[H{name}: a 96x48 px gradient with a white ring should show below.\r\n\r\n")?;
        tty.write_all(seq.as_bytes())?;
        write!(tty, "\r\n\r\n\r\n\r\n\r\nDoes the picture show? y or n (q to stop)\r\n")?;
        tty.flush()?;
        enable_raw_mode()?;
        let answer = loop {
            if let Event::Key(k) = event::read()?
                && k.kind != KeyEventKind::Release
            {
                match k.code {
                    KeyCode::Char('y') => break Some(true),
                    KeyCode::Char('n') => break Some(false),
                    KeyCode::Char('q') | KeyCode::Esc => break None,
                    _ => {}
                }
            }
        };
        disable_raw_mode()?;
        // kitty images stay until deleted
        tty.write_all(b"\x1b_Ga=d\x1b\\\x1b[2J\x1b[H")?;
        match answer {
            Some(v) => seen.push(format!("\"{name}\":{v}")),
            None => break,
        }
    }
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    Ok(format!(
        "{{\"termProgram\":{},\"herdr\":{},\"answers\":{},\"shows\":{{{}}}}}",
        env("TERM_PROGRAM").map_or("null".into(), |v| format!("\"{v}\"")),
        horizon_tui::caps::Env::from_process().herdr,
        auto.to_json(),
        seen.join(",")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replies_parse() {
        let a = parse("\x1b_Gi=31;OK\x1b\\\x1b]1337;ReportCellSize=17.0;8.0\x07\x1b[6;17;8t\x1b[?62;4;22c");
        assert_eq!(a, Answers { kitty: true, iterm2: true, sixel: true, cell_px: Some((8, 17)), answered: true });
        let none = parse("\x1b[?1;2c");
        assert_eq!(none, Answers { answered: true, ..Default::default() });
    }

    #[test]
    fn the_png_is_well_formed() {
        let p = png(&pixels());
        assert_eq!(&p[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&p[12..16], b"IHDR");
        assert!(p.ends_with(&[0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82]), "IEND with its CRC");
    }
}
