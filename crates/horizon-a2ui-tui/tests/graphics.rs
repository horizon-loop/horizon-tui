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
    let bin = Path::new(env!("CARGO_BIN_EXE_horizon-a2ui-tui"));
    let pty = native_pty_system().openpty(PtySize { rows: 24, cols: 80, pixel_width: 0, pixel_height: 0 }).unwrap();
    let mut cmd = CommandBuilder::new(bin);
    // --theme and --color skip the OSC 11 question, so the graphics queries are the only ones
    cmd.args(["--probe", "--theme", "dark", "--color", "truecolor"]);
    cmd.env("TERM", term);
    for k in ["TERM_PROGRAM", "TMUX", "HERDR_PANE_ID", "HERDR_ENV", "HC_TERMINAL_ID", "KITTY_WINDOW_ID", "NO_COLOR"] {
        cmd.env_remove(k);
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
