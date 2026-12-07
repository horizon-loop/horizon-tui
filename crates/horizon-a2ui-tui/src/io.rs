//! The terminal: /dev/tty for drawing and keys (stdin and stdout belong to the host), the alternate screen, and a
//! panic hook that gives the terminal back.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, Ordering};

use crossterm::event::{DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture};
use crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode};
use crossterm::{cursor, execute};
use horizon_tui::color::{Color as HzColor, Depth, nearest_xterm};
use horizon_tui::kitty::{self, Kitty, Picture};
use horizon_tui::screen::{Attrs, Screen};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::Widget;

pub struct Tty {
    pub terminal: Terminal<CrosstermBackend<File>>,
    mouse: bool,
    /// The rich mode's pictures in the terminal.
    kitty: Kitty,
}

/// Pictures were placed: on the way out they are deleted.
static PICTURES: AtomicBool = AtomicBool::new(false);

fn open_tty() -> io::Result<File> {
    OpenOptions::new().read(true).write(true).open("/dev/tty")
}

/// Puts the terminal back: leaves the alternate screen, shows the cursor, stops mouse and paste reporting.
pub fn restore(mouse: bool) {
    if let Ok(mut tty) = open_tty() {
        if mouse {
            // and the pointer shape back, where point and ask changed it (OSC 22; ignored elsewhere)
            let _ = tty.write_all(b"\x1b]22;default\x07");
            let _ = execute!(tty, DisableMouseCapture);
        }
        if PICTURES.load(Ordering::Relaxed) {
            let _ = tty.write_all(kitty::DELETE_ALL.as_bytes());
        }
        let _ = execute!(tty, DisableBracketedPaste, LeaveAlternateScreen, cursor::Show);
        let _ = tty.flush();
    }
    let _ = disable_raw_mode();
}

impl Tty {
    pub fn open(mouse: bool) -> io::Result<Tty> {
        let mut out = open_tty()?;
        enable_raw_mode()?;
        execute!(out, EnterAlternateScreen, EnableBracketedPaste, cursor::Hide)?;
        if mouse {
            execute!(out, EnableMouseCapture)?;
        }
        let hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            restore(mouse);
            hook(info);
        }));
        let terminal = Terminal::new(CrosstermBackend::new(out))?;
        Ok(Tty { terminal, mouse, kitty: Kitty::default() })
    }

    pub fn size(&self) -> (i32, i32) {
        self.terminal.size().map(|s| (s.width as i32, s.height as i32)).unwrap_or((80, 24))
    }

    pub fn draw(&mut self, screen: &Screen, depth: Depth, ascii: bool) -> io::Result<()> {
        self.terminal.draw(|f| {
            let area = f.area();
            f.render_widget(Cells { screen, depth, ascii }, area);
        })?;
        Ok(())
    }

    /// The rich mode: brings the terminal's pictures to this frame's (after [`Tty::draw`]).
    pub fn pictures(&mut self, pictures: &[Picture]) -> io::Result<()> {
        let seqs = self.kitty.frame(pictures);
        if seqs.is_empty() {
            return Ok(());
        }
        PICTURES.store(true, Ordering::Relaxed);
        let out = self.terminal.backend_mut();
        out.write_all(seqs.as_bytes())?;
        out.flush()
    }

    /// After a resize: the terminal clears the screen and the placements with it.
    pub fn resized(&mut self) {
        self.kitty.replace_all();
    }

    /// Writes raw sequences (OSC 9/777 notifications, OSC 52 clipboard, the bell with `--bell`).
    pub fn write_raw(&mut self, seqs: &[String]) -> io::Result<()> {
        let out = self.terminal.backend_mut();
        for s in seqs {
            out.write_all(s.as_bytes())?;
        }
        out.flush()
    }
}

impl Drop for Tty {
    fn drop(&mut self) {
        restore(self.mouse);
    }
}

fn color(c: Option<HzColor>, depth: Depth) -> Color {
    match (c, depth) {
        (None, _) => Color::Reset,
        (Some(HzColor::Ansi(i)), _) => Color::Indexed(i),
        (Some(HzColor::Rgb(rgb)), Depth::Ansi256) => Color::Indexed(nearest_xterm(rgb)),
        (Some(HzColor::Rgb(rgb)), _) => Color::Rgb(rgb.0, rgb.1, rgb.2),
    }
}

/// A [`Screen`] as a ratatui widget, cell for cell.
struct Cells<'a> {
    screen: &'a Screen,
    depth: Depth,
    /// `--ascii`: the drawing glyphs as ASCII.
    ascii: bool,
}

/// An ASCII stand-in for a drawing glyph; text passes through.
pub fn ascii(ch: char) -> char {
    match ch {
        '╭' | '╮' | '╰' | '╯' | '├' | '┤' => '+',
        '─' | '┄' | '▄' | '▀' => '-',
        '│' | '┆' | '┃' | '▕' | '▏' => '|',
        '▁' | '▔' | '▗' | '▖' | '▝' | '▘' => ' ',
        '\u{e0b6}' | '▐' => '[',
        '\u{e0b4}' | '▌' => ']',
        '\u{e0b7}' => '(',
        '\u{e0b5}' => ')',
        '◉' | '●' => '*',
        '○' | '◌' => 'o',
        '✓' => 'v',
        '✕' | '×' => 'x',
        '✶' => '*',
        '▾' | '↓' => 'v',
        '▴' | '↑' => '^',
        '▸' | '▶' | '➜' => '>',
        '⋯' | '…' => '~',
        '“' | '”' => '"',
        '·' | '•' => '-',
        '⚠' => '!',
        c => c,
    }
}

impl Widget for Cells<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let s = self.screen;
        let mut cache: std::collections::HashMap<horizon_tui::Rgb, u8> = std::collections::HashMap::new();
        let mut col = |c: Option<HzColor>| match (c, self.depth) {
            (Some(HzColor::Rgb(rgb)), Depth::Ansi256) => {
                Color::Indexed(*cache.entry(rgb).or_insert_with(|| nearest_xterm(rgb)))
            }
            _ => color(c, self.depth),
        };
        for y in 0..(area.height as i32).min(s.h) {
            for x in 0..(area.width as i32).min(s.w) {
                let Some(cell) = s.cell(x, y) else { continue };
                if cell.cont {
                    continue;
                }
                // a cell over chrome pixels keeps the terminal's default background, so the picture shows
                let bg = if cell.pix { Color::Reset } else { col(cell.bg) };
                let mut style = Style::default().fg(col(cell.fg)).bg(bg);
                let mut m = Modifier::empty();
                if cell.attrs.contains(Attrs::BOLD) {
                    m |= Modifier::BOLD;
                }
                if cell.attrs.contains(Attrs::ITALIC) {
                    m |= Modifier::ITALIC;
                }
                if cell.attrs.contains(Attrs::UNDERLINE) {
                    m |= Modifier::UNDERLINED;
                }
                if cell.attrs.contains(Attrs::REVERSE) {
                    m |= Modifier::REVERSED;
                }
                style = style.add_modifier(m);
                let pos = (area.x + x as u16, area.y + y as u16);
                let mut tmp = [0u8; 4];
                let ch = if self.ascii { ascii(cell.ch) } else { cell.ch };
                buf[pos].set_symbol(ch.encode_utf8(&mut tmp)).set_style(style);
            }
        }
    }
}
