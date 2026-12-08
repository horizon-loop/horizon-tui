//! The rich-mode decision in a real pseudo-terminal: `--probe` asks the pane (kitty's query, the cell size, DA1)
//! and reports `rich`; a terminal that answers kitty's query with a cell size gets kitty, one that stays silent
//! gets cells once the 600 ms wait runs out.

use std::io::{Read, Write};
use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use serde_json::Value;

/// Runs `--probe` in a pseudo-terminal under `term`; `answer` is written once the queries arrive (`None`: silence).
/// Returns the probe's JSON and how long it took.
fn probe(term: &str, answer: Option<&[u8]>) -> (Value, Duration) {
    probe_in(&[("TERM", term)], answer)
}

/// [`probe`] with these environment variables (TERM among them).
fn probe_in(vars: &[(&str, &str)], answer: Option<&[u8]>) -> (Value, Duration) {
    let bin = Path::new(env!("CARGO_BIN_EXE_horizon-a2ui-tui"));
    let pty = native_pty_system().openpty(PtySize { rows: 24, cols: 80, pixel_width: 0, pixel_height: 0 }).unwrap();
    let mut cmd = CommandBuilder::new(bin);
    // --theme and --color skip the OSC 11 question, so the graphics queries are the only ones
    cmd.args(["--probe", "--theme", "dark", "--color", "truecolor"]);
    for k in ["TERM_PROGRAM", "TMUX", "HERDR_PANE_ID", "HERDR_ENV", "HC_TERMINAL_ID", "KITTY_WINDOW_ID", "NO_COLOR"] {
        cmd.env_remove(k);
    }
    for (k, v) in vars {
        cmd.env(k, v);
    }
    let start = Instant::now();
    let mut child = pty.slave.spawn_command(cmd).unwrap();
    drop(pty.slave);
    let mut reader = pty.master.try_clone_reader().unwrap();
    let mut writer = pty.master.take_writer().unwrap();
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let mut seen = Vec::new();
    let mut answered = false;
    while start.elapsed() < Duration::from_secs(10) {
        if let Ok(chunk) = rx.recv_timeout(Duration::from_millis(20)) {
            seen.extend(chunk);
        }
        let text = String::from_utf8_lossy(&seen);
        if !answered && text.contains("\x1b[c") {
            answered = true;
            if let Some(a) = answer {
                writer.write_all(a).unwrap();
                writer.flush().unwrap();
            }
        }
        if let Some(i) = text.find("{\"depth\"")
            && let Some(end) = text[i..].find('\n')
        {
            let json = text[i..i + end].trim_end().to_owned();
            let took = start.elapsed();
            let _ = child.wait();
            return (serde_json::from_str(&json).unwrap(), took);
        }
    }
    let _ = child.kill();
    panic!("no probe output: {:?}", String::from_utf8_lossy(&seen));
}

#[test]
fn kitty_answering_with_a_cell_size_turns_the_rich_mode_on() {
    let (v, _) = probe("xterm-kitty", Some(b"\x1b_Gi=31;OK\x1b\\\x1b[6;17;8t\x1b[?62;22c"));
    assert_eq!(v["rich"], "kitty", "{v}");
    assert_eq!(v["richCellPx"], serde_json::json!([8, 17]));
    assert_eq!(v["graphics"]["kitty"], true);
}

#[test]
fn a_herdr_app_pane_answering_kitty_gets_the_rich_mode_at_its_9x20_cells() {
    // what a Herdr.app pane sets and answers (Andrei's --probe there)
    let vars = [("TERM", "xterm-256color"), ("TERM_PROGRAM", "ghostty"), ("HC_TERMINAL_ID", "t12")];
    let (v, _) = probe_in(&vars, Some(b"\x1b_Gi=31;OK\x1b\\\x1b[6;20;9t\x1b[?62;22c"));
    assert_eq!((v["rich"].as_str(), v["herdr"].as_bool()), (Some("kitty"), Some(true)), "{v}");
    assert_eq!(v["richCellPx"], serde_json::json!([9, 20]));
    // a background herdr-core terminal answers without kitty: cells
    let (v, _) = probe_in(&vars, Some(b"\x1b[6;20;10t\x1b[?62;22c"));
    assert_eq!(v["rich"], "cells", "{v}");
}

#[test]
fn a_silent_terminal_gets_cells_after_the_wait() {
    let (v, took) = probe("xterm-256color", None);
    assert_eq!(v["rich"], "cells", "{v}");
    assert_eq!(v["graphics"]["answered"], false);
    assert!(took >= Duration::from_millis(600), "it waits the 600 ms out: {took:?}");
}

#[test]
fn device_attributes_without_kitty_mean_cells_at_once() {
    let (v, took) = probe("xterm-256color", Some(b"\x1b[6;16;8t\x1b[?62;22c"));
    assert_eq!((v["rich"].as_str(), v["richWhy"].as_str()), (Some("cells"), Some("no kitty graphics")), "{v}");
    assert!(took < Duration::from_millis(600), "DA1 ends the wait: {took:?}");
}

fn quote(p: &Path) -> String {
    format!("'{}'", p.to_string_lossy().replace('\'', "'\\''"))
}

#[test]
fn the_rich_mode_places_a_cards_chrome_and_deletes_it_with_the_card() {
    // kitty with 8x16 px cells; a Herdr.app pane with 9x20
    placement("kitty", &[("TERM", "xterm-kitty")], b"\x1b_Gi=31;OK\x1b\\\x1b[6;16;8t\x1b[?62;22c", (8, 16));
    placement(
        "herdr",
        &[("TERM", "xterm-256color"), ("TERM_PROGRAM", "ghostty"), ("HC_TERMINAL_ID", "t12")],
        b"\x1b_Gi=31;OK\x1b\\\x1b[6;20;9t\x1b[?62;22c",
        (9, 20),
    );
}

/// Runs the options card in a pseudo-terminal that answers `answer` with `vars` set; checks its picture is sent,
/// placed at the pane's width in `cell` pixels, scrolled, deleted with deleteSurface and cleared on q.
fn placement(name: &str, vars: &[(&str, &str)], answer: &[u8], cell: (u32, u32)) {
    let dir = std::env::temp_dir();
    let card = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/feed/options.jsonl");
    let first = std::fs::read_to_string(&card).unwrap();
    let sid = first.split("\"surfaceId\": \"").nth(1).and_then(|s| s.split('"').next()).unwrap().to_owned();
    let del = dir.join(format!("hz-a2ui-tui-rich-del-{name}-{}.jsonl", std::process::id()));
    std::fs::write(&del, format!("{{\"version\": \"1.0\", \"deleteSurface\": {{\"surfaceId\": \"{sid}\"}}}}\n"))
        .unwrap();
    let bin = Path::new(env!("CARGO_BIN_EXE_horizon-a2ui-tui"));
    let more = |n: &str| quote(&Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fixtures/feed/{n}.jsonl")));
    // the card and two more (taller than the pane, so it scrolls), then the card's deleteSurface; stdin stays open
    // so only q ends the pane
    let script = format!(
        "(cat {} {} {}; sleep 4; cat {}; sleep 20) | {} --graphics auto --theme dark --color truecolor > /dev/null",
        quote(&card),
        more("steps"),
        more("goahead"),
        quote(&del),
        quote(bin)
    );
    let pty = native_pty_system().openpty(PtySize { rows: 34, cols: 100, pixel_width: 0, pixel_height: 0 }).unwrap();
    let mut cmd = CommandBuilder::new("sh");
    cmd.args(["-c", &script]);
    for k in ["TERM_PROGRAM", "TMUX", "HERDR_PANE_ID", "HERDR_ENV", "HC_TERMINAL_ID", "KITTY_WINDOW_ID", "NO_COLOR"] {
        cmd.env_remove(k);
    }
    for (k, v) in vars {
        cmd.env(k, v);
    }
    let mut child = pty.slave.spawn_command(cmd).unwrap();
    drop(pty.slave);
    let mut reader = pty.master.try_clone_reader().unwrap();
    let mut writer = pty.master.take_writer().unwrap();
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let mut seen = Vec::new();
    let wait_for = |what: &str, seen: &mut Vec<u8>| {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(10) {
            if String::from_utf8_lossy(seen).contains(what) {
                return true;
            }
            if let Ok(chunk) = rx.recv_timeout(Duration::from_millis(50)) {
                seen.extend(chunk);
            }
        }
        false
    };
    assert!(wait_for("\x1b[c", &mut seen), "the startup query");
    writer.write_all(answer).unwrap();
    writer.flush().unwrap();
    assert!(wait_for("\x1b_Ga=t,f=100,i=1,q=2,", &mut seen), "the card's chrome is sent as a PNG");
    assert!(wait_for(",z=-1073741825,C=1,q=2\x1b\\", &mut seen), "and placed under the cells");
    let text = String::from_utf8_lossy(&seen).into_owned();
    let at = format!("\x1b_Ga=p,i=1,p=1,x=0,y=0,w={},", 100 * cell.0);
    assert!(text.contains(&at), "{name}: at the pane's width in its cells: {text:?}");
    // PageDown: the card's picture is placed again from a later row of it (whole rows of its cells) or unplaced
    let before = seen.len();
    writer.write_all(b"\x1b[6~").unwrap();
    writer.flush().unwrap();
    let moved = |seen: &[u8]| {
        let t = String::from_utf8_lossy(&seen[before..]).into_owned();
        t.contains("\x1b_Ga=d,d=i,i=1,q=2\x1b\\")
            || t.split("\x1b_Ga=p,i=1,p=1,x=0,y=").skip(1).any(|r| {
                r.split(',').next().and_then(|y| y.parse::<u32>().ok()).is_some_and(|y| y > 0 && y % cell.1 == 0)
            })
    };
    let start = Instant::now();
    while !moved(&seen) && start.elapsed() < Duration::from_secs(5) {
        if let Ok(chunk) = rx.recv_timeout(Duration::from_millis(50)) {
            seen.extend(chunk);
        }
    }
    assert!(moved(&seen), "{name}: scrolling moves the picture by whole rows of {cell:?}");
    assert!(wait_for("\x1b_Ga=d,d=I,i=1,q=2\x1b\\", &mut seen), "deleteSurface deletes the picture");
    writer.write_all(b"q").unwrap();
    writer.flush().unwrap();
    assert!(wait_for("\x1b_Ga=d,d=A,q=2\x1b\\", &mut seen), "quitting deletes every picture");
    let _ = child.kill();
    let _ = std::fs::remove_file(&del);
}
