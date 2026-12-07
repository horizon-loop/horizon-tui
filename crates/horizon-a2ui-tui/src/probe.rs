//! `--probe-mouse`: measures what this terminal passes to an app for point and ask. It lists every pointer event
//! with its modifiers as it arrives, sets the help pointer (OSC 22) and asks whether it shows, then prints a JSON
//! summary on stdout.

use std::collections::BTreeSet;
use std::io::{self, Write};

use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind};
use crossterm::{cursor, queue, style, terminal};

use crate::io::Tty;

fn mods(m: KeyModifiers) -> String {
    let mut v = Vec::new();
    for (bit, name) in [
        (KeyModifiers::SHIFT, "shift"),
        (KeyModifiers::ALT, "alt"),
        (KeyModifiers::CONTROL, "ctrl"),
        (KeyModifiers::SUPER, "super"),
    ] {
        if m.contains(bit) {
            v.push(name);
        }
    }
    if v.is_empty() { "none".into() } else { v.join("+") }
}

const STEPS: [&str; 7] = [
    "Measuring what this terminal sends for point and ask. Do each step in this pane:",
    "  1. click once           2. ⌥ Option-click        3. ⌃ Control-click",
    "  4. ⇧ Shift-click        5. ⌘ Command-click       6. hold ⌥ and move the pointer",
    "  7. hold ⌃ and move the pointer",
    "The pointer was just set to the help shape (an arrow with a question mark).",
    "Press y if it shows that shape over this pane, n if not. Then q to finish.",
    "",
];

/// Runs the probe in the terminal; returns the JSON summary.
pub fn mouse() -> io::Result<String> {
    let mut tty = Tty::open(true)?;
    let (mut clicks, mut moves) = (BTreeSet::new(), BTreeSet::new());
    let mut log: Vec<String> = Vec::new();
    let mut help: Option<bool> = None;
    tty.write_raw(&["\x1b]22;help\x07".to_owned()])?;
    loop {
        {
            let out = tty.terminal.backend_mut();
            queue!(out, terminal::Clear(terminal::ClearType::All))?;
            for (i, l) in STEPS.iter().enumerate() {
                queue!(out, cursor::MoveTo(1, i as u16), style::Print(l))?;
            }
            let state = format!(
                "clicks: {}   motion: {}   help pointer: {}",
                if clicks.is_empty() {
                    "none yet".into()
                } else {
                    clicks.iter().cloned().collect::<Vec<String>>().join(", ")
                },
                if moves.is_empty() {
                    "none yet".into()
                } else {
                    moves.iter().cloned().collect::<Vec<String>>().join(", ")
                },
                match help {
                    Some(true) => "yes",
                    Some(false) => "no",
                    None => "?",
                }
            );
            queue!(out, cursor::MoveTo(1, STEPS.len() as u16), style::Print(&state))?;
            for (i, l) in log.iter().rev().take(10).enumerate() {
                queue!(out, cursor::MoveTo(1, STEPS.len() as u16 + 2 + i as u16), style::Print(l))?;
            }
            out.flush()?;
        }
        match event::read()? {
            Event::Key(k) if k.kind != KeyEventKind::Release => match k.code {
                KeyCode::Char('q') | KeyCode::Esc => break,
                KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => break,
                KeyCode::Char('y') => help = Some(true),
                KeyCode::Char('n') => help = Some(false),
                _ => {}
            },
            Event::Mouse(m) => {
                let mm = mods(m.modifiers);
                match m.kind {
                    MouseEventKind::Down(b) => {
                        let b = match b {
                            MouseButton::Left => "left",
                            MouseButton::Right => "right",
                            MouseButton::Middle => "middle",
                        };
                        clicks.insert(format!("{b}:{mm}"));
                        log.push(format!("click {b} with {mm} at {},{}", m.column, m.row));
                    }
                    MouseEventKind::Moved if moves.insert(mm.clone()) => log.push(format!("motion with {mm}")),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    tty.write_raw(&["\x1b]22;default\x07".to_owned()])?;
    drop(tty);
    let list = |s: &BTreeSet<String>| s.iter().map(|x| format!("\"{x}\"")).collect::<Vec<_>>().join(",");
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let q = |v: Option<String>| v.map_or("null".into(), |v| format!("\"{}\"", v.replace('"', "'")));
    Ok(format!(
        "{{\"termProgram\":{},\"term\":{},\"herdr\":{},\"clicks\":[{}],\"motion\":[{}],\"helpPointer\":{}}}",
        q(env("TERM_PROGRAM")),
        q(env("TERM")),
        env("HERDR_PANE_ID").is_some() || env("HERDR_ENV").as_deref() == Some("1"),
        list(&clicks),
        list(&moves),
        help.map_or("null".into(), |b| b.to_string()),
    ))
}
