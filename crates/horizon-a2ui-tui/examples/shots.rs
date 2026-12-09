//! The README screenshots' pane buffers, from the renderer itself: each shot drives the app with bluedoc's feed
//! fixtures and keys, then writes the frame's cells as JSON and, in the rich mode, each card's chrome picture as the
//! PNG the kitty writer would send. Cells are 16 x 34 px: 13 pt type at 2x. `tools/shots.py` runs this and draws
//! the cells over the pictures in a terminal font.
//!
//! With `--film NAME`, it plays one of FILMS instead: a scripted session, one frame per beat, and `film.json` with
//! each beat's hold time, what it shows, and the lines the pane wrote to stdout on it.
//!
//! ```sh
//! cargo run --release --example shots -- OUT_DIR
//! cargo run --release --example shots -- --film answer --scheme dark --mode rich OUT_DIR
//! ```

use std::path::{Path, PathBuf};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use horizon_a2ui_tui::app::{App, Look, Opts};
use horizon_tui::caps::Graphics;
use horizon_tui::color::{Color, Depth, Scheme, TANGO};
use horizon_tui::theme::Tok;
use horizon_tui::{Attrs, Screen};
use serde_json::{Value, json};

const COLS: i32 = 100;
const CELL: (u32, u32) = (16, 34);

/// What a shot shows: its cards, then what the reader did.
struct Shot {
    name: &'static str,
    cards: &'static [&'static str],
    asks: bool,
    act: fn(&mut App),
}

fn press(a: &mut App, code: KeyCode, mods: KeyModifiers) {
    a.key(KeyEvent::new(code, mods));
    a.frame();
}

/// Where `text` starts on screen.
fn at(a: &mut App, text: &str) -> (u16, u16) {
    let shown = a.frame().plain();
    shown
        .lines()
        .enumerate()
        .find_map(|(y, l)| l.find(text).map(|x| (l[..x].chars().count() as u16, y as u16)))
        .unwrap_or_else(|| panic!("{text:?} is on screen:\n{shown}"))
}

const SHOTS: &[Shot] = &[
    // the options card with Tell me more picked: its field open, the key reads Ask
    Shot {
        name: "options",
        cards: &["header", "options"],
        asks: false,
        act: |a| {
            for _ in 0..4 {
                press(a, KeyCode::Down, KeyModifiers::NONE);
            }
            press(a, KeyCode::Char(' '), KeyModifiers::NONE);
        },
    },
    // a go-ahead and the steps it waits on, the first key focused
    Shot { name: "goahead-steps", cards: &["header", "goahead", "steps"], asks: false, act: |_| {} },
    // point and ask: ⌥-click an option, type the question
    Shot {
        name: "ask",
        cards: &["header", "options"],
        asks: true,
        act: |a| {
            let (column, row) = at(a, "Fixed 1 s");
            let click = |kind| MouseEvent { kind, column, row, modifiers: KeyModifiers::ALT };
            a.mouse(click(MouseEventKind::Moved));
            a.mouse(click(MouseEventKind::Down(MouseButton::Left)));
            a.frame();
            for c in "Why five tries, not three?".chars() {
                press(a, KeyCode::Char(c), KeyModifiers::NONE);
            }
        },
    },
];

/// One frame of a film: what happens, then how long the frame holds.
struct Beat {
    hold_ms: u32,
    note: &'static str,
    act: fn(&mut App),
}

struct Film {
    name: &'static str,
    asks: bool,
    beats: &'static [Beat],
}

/// The host's header line after an answer: bluedoc's counts as the feed moves the card along.
fn counts(a: &mut App, text: &str) {
    a.line(
        &json!({"version": "1.0", "updateDataModel": {"surfaceId": "feed", "path": "/counts", "value": text}})
            .to_string(),
    );
    a.frame();
}

const FILMS: &[Film] = &[
    // the feed answering a question: the card arrives, the reader picks and sends, the answer goes back
    Film {
        name: "answer",
        asks: false,
        beats: &[
            Beat { hold_ms: 900, note: "The pane, listening", act: |a| feed(a, "header") },
            Beat { hold_ms: 2200, note: "The agent asks: an options card arrives", act: |a| feed(a, "options") },
            Beat {
                hold_ms: 900,
                note: "Down: from the recommended option to the next",
                act: |a| press(a, KeyCode::Down, KeyModifiers::NONE),
            },
            Beat {
                hold_ms: 1400,
                note: "Space picks Fixed 1 s, 5 tries",
                act: |a| press(a, KeyCode::Char(' '), KeyModifiers::NONE),
            },
            Beat {
                hold_ms: 1800,
                note: "Enter sends the answer: one action line to the host",
                act: |a| press(a, KeyCode::Enter, KeyModifiers::NONE),
            },
            Beat {
                hold_ms: 1400,
                note: "The host counts it answered",
                act: |a| counts(a, "1 open · 2 answered · 0 sent"),
            },
            Beat { hold_ms: 2600, note: "The agent has it", act: |a| counts(a, "1 open · 1 answered · 1 sent") },
        ],
    },
];

/// Plays a film: the height its busiest frame needs, then each beat's frame and the lines it wrote.
fn play(film: &Film, scheme: Scheme, sname: &str, rich: bool, out: &Path) {
    let mut probe = new_app(scheme, rich, film.asks, 200);
    let mut h = 0;
    for beat in film.beats {
        (beat.act)(&mut probe);
        h = h.max(rows_needed(&mut probe));
    }
    let mut a = new_app(scheme, rich, film.asks, h);
    let mut frames = Vec::new();
    for (i, beat) in film.beats.iter().enumerate() {
        (beat.act)(&mut a);
        let stem = format!("frame-{i:03}");
        dump(&mut a, out, &stem, scheme, sname);
        let lines: Vec<Value> = a
            .out
            .drain(..)
            .map(|l| {
                let mut v: Value = serde_json::from_str(&l).expect("a JSON line");
                // an action's timestamp is the clock's; a film keeps one, so its output stays the same
                if let Some(t) = v.pointer_mut("/action/timestamp") {
                    *t = Value::String("2026-12-09T12:00:00.000Z".into());
                }
                v
            })
            .collect();
        frames.push(json!({"frame": stem, "holdMs": beat.hold_ms, "note": beat.note, "stdout": lines}));
    }
    let doc =
        json!({"film": film.name, "scheme": sname, "mode": if rich { "rich" } else { "cells" }, "frames": frames});
    std::fs::write(out.join("film.json"), serde_json::to_string_pretty(&doc).expect("json")).expect("film.json");
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/feed")
}

fn new_app(scheme: Scheme, rich: bool, asks: bool, h: i32) -> App {
    // a terminal in HorizonUI's own background: the canvas in dark, white in light; Nerd Font icons and round caps,
    // as Ghostty and Rex draw them
    let base = Screen::with_default_base(1, 1, scheme, Depth::TrueColor).base;
    let look = Look { scheme, depth: Depth::TrueColor, base, round: true, nerd: true };
    let graphics = if rich { Graphics::Kitty { cell_px: CELL } } else { Graphics::Cells };
    App::new(COLS, h, look, Opts { asks, data_changes: true, graphics, ..Opts::default() })
}

/// Feeds a fixture's lines to the pane, as the host pipes them.
fn feed(a: &mut App, card: &str) {
    let text = std::fs::read_to_string(fixtures().join(format!("{card}.jsonl"))).expect("a feed fixture");
    for l in text.lines() {
        a.line(l);
    }
    a.frame();
}

fn app(shot: &Shot, scheme: Scheme, rich: bool, h: i32) -> App {
    let mut a = new_app(scheme, rich, shot.asks, h);
    for card in shot.cards {
        feed(&mut a, card);
    }
    (shot.act)(&mut a);
    a
}

fn hex(c: Option<Color>) -> Value {
    match c {
        None => Value::Null,
        Some(Color::Rgb(rgb)) => Value::String(rgb.hex()),
        Some(Color::Ansi(i)) => Value::String(TANGO[i as usize].hex()),
    }
}

/// The rows the shot needs: its content (text, and in the rich mode the cards' pictures, whose last rows hold no
/// text), a blank row, the key bar.
fn rows_needed(a: &mut App) -> i32 {
    let text = a.frame().plain();
    let lines: Vec<&str> = text.lines().collect();
    let last = lines[..lines.len().saturating_sub(1)].iter().rposition(|l| !l.trim().is_empty()).unwrap_or(0);
    let pictures = a.pictures.iter().filter(|p| p.rows > 0).map(|p| p.row + p.rows - 1).max().unwrap_or(0);
    last.max(pictures as usize) as i32 + 3
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.iter().position(|a| a == name).map(|i| args[i + 1].as_str());
    let out = PathBuf::from(args.last().expect("usage: shots [--film NAME --scheme S --mode M] OUT_DIR"));
    std::fs::create_dir_all(&out).expect("the output folder");
    if let Some(name) = flag("--film") {
        let film = FILMS.iter().find(|f| f.name == name).unwrap_or_else(|| panic!("no film {name:?}"));
        let (scheme, sname) = match flag("--scheme").unwrap_or("dark") {
            "light" => (Scheme::Light, "light"),
            _ => (Scheme::Dark, "dark"),
        };
        let rich = flag("--mode").unwrap_or("rich") == "rich";
        return play(film, scheme, sname, rich, &out);
    }
    for shot in SHOTS {
        for (scheme, sname) in [(Scheme::Dark, "dark"), (Scheme::Light, "light")] {
            for (rich, mode) in [(true, "rich"), (false, "cells")] {
                if shot.name == "ask" && (scheme != Scheme::Dark || !rich) {
                    continue;
                }
                let h = rows_needed(&mut app(shot, scheme, rich, 200));
                let mut a = app(shot, scheme, rich, h);
                dump(&mut a, &out, &format!("{}-{mode}-{sname}", shot.name), scheme, sname);
            }
        }
    }
}

/// Writes the frame's cells as `STEM.json` and its pictures as `STEM-N.png`.
fn dump(a: &mut App, out: &Path, stem: &str, scheme: Scheme, sname: &str) {
    let s = a.frame();
    let base = s.base.hex();
    let rows: Vec<Value> = (0..s.h)
        .map(|y| {
            Value::Array(
                (0..s.w)
                    .map(|x| {
                        let c = s.cell(x, y).expect("a cell");
                        let bg = if c.pix { Value::Null } else { hex(c.bg) };
                        json!([c.ch.to_string(), hex(c.fg), bg, c.attrs.letters(), c.cont])
                    })
                    .collect(),
            )
        })
        .collect();
    let pictures: Vec<Value> = a
        .pictures
        .iter()
        .filter(|p| p.rows > 0)
        .enumerate()
        .map(|(i, p)| {
            let file = format!("{stem}-{i}.png");
            std::fs::write(out.join(&file), &*p.png).expect("a picture");
            json!({"file": file, "col": p.col, "row": p.row, "srcRow": p.src_row, "cols": p.cols, "rows": p.rows})
        })
        .collect();
    let fg = Tok::Fg.value(scheme).rgb.hex();
    let doc = json!({"w": s.w, "h": s.h, "cell": [CELL.0, CELL.1], "scheme": sname, "base": base,
                                 "fg": fg, "bold": Attrs::BOLD.letters(), "rows": rows, "pictures": pictures});
    std::fs::write(out.join(format!("{stem}.json")), doc.to_string()).expect("the cells");
    println!("{stem}: {}x{} cells, {} pictures", s.w, s.h, a.pictures.len());
}
