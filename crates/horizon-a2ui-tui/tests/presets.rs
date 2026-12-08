//! bluedoc's six card kinds, its feed header and composer (fixtures from bluedoc's own `feed.py`): each validates
//! strictly, draws as its snapshot in `tests/snapshots/`, and answers through keys with the expected lines.
//!
//! `UPDATE_SNAPSHOTS=1 cargo test -p horizon-a2ui-tui --test presets` rewrites the snapshots; review them as text.

use std::path::Path;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use horizon_a2ui_tui::app::{App, Look, Opts};
use horizon_tui::color::{Depth, Scheme};
use horizon_tui::theme::Tok;
use serde_json::Value;

fn dir() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn app(w: i32, h: i32) -> App {
    let look = Look {
        scheme: Scheme::Dark,
        depth: Depth::TrueColor,
        base: Tok::Canvas.value(Scheme::Dark).rgb,
        round: true,
        nerd: false,
    };
    App::new(w, h, look, Opts { data_changes: true, asks: true, ..Opts::default() })
}

fn feed(app: &mut App, names: &[&str]) {
    for name in names {
        let text = std::fs::read_to_string(dir().join(format!("tests/fixtures/feed/{name}.jsonl"))).unwrap();
        for l in text.lines() {
            app.line(l);
        }
    }
    let errors: Vec<&String> = app.out.iter().filter(|l| l.contains("\"error\"")).collect();
    assert!(errors.is_empty(), "{names:?} fails strict validation: {errors:#?}");
}

fn press(app: &mut App, code: KeyCode) {
    app.key(KeyEvent::new(code, KeyModifiers::NONE));
    app.frame();
}

fn typed(app: &mut App, text: &str) {
    for c in text.chars() {
        press(app, KeyCode::Char(c));
    }
}

fn lines(app: &mut App) -> Vec<Value> {
    app.out.drain(..).map(|l| serde_json::from_str(&l).unwrap()).collect()
}

/// With `DUMP_CELLS=<dir>`, also writes the frame's cells in the design painter's golden format, to look at it the
/// way the design screens show (`plans/horizon-tui-design.paint.py` draws such grids).
fn dump(name: &str, screen: &horizon_tui::Screen) {
    let Some(dir) = std::env::var_os("DUMP_CELLS") else { return };
    let hex = |c: Option<horizon_tui::Color>| match c {
        None => Value::Null,
        Some(horizon_tui::Color::Rgb(rgb)) => Value::String(rgb.hex()),
        Some(horizon_tui::Color::Ansi(i)) => Value::String(horizon_tui::color::TANGO[i as usize].hex()),
    };
    let rows: Vec<Value> = (0..screen.h)
        .map(|y| {
            let cells: Vec<Value> = (0..screen.w)
                .map(|x| {
                    let c = screen.cell(x, y).unwrap();
                    serde_json::json!([c.ch.to_string(), hex(c.fg), hex(c.bg), c.attrs.letters()])
                })
                .collect();
            Value::Array(cells)
        })
        .collect();
    let doc = serde_json::json!({"w": screen.w, "h": screen.h, "bg0": screen.base.hex(), "cells": rows});
    std::fs::write(Path::new(&dir).join(format!("{name}.json")), doc.to_string()).unwrap();
}

fn snapshot(name: &str, app: &mut App) {
    let screen = app.frame();
    dump(name, &screen);
    let text: String = screen.plain().lines().map(|l| l.trim_end().to_owned() + "\n").collect();
    let path = dir().join(format!("tests/snapshots/{name}.txt"));
    if std::env::var_os("UPDATE_SNAPSHOTS").is_some() || !path.exists() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &text).unwrap();
    }
    let want = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text, want, "{name}: the pane differs from tests/snapshots/{name}.txt\n{text}");
}

#[test]
fn options_card_picks_and_answers() {
    let mut a = app(100, 34);
    feed(&mut a, &["header", "options", "compose"]);
    a.frame();
    snapshot("options", &mut a);
    // focus starts on the first option; ↓ to "Fixed", Space picks it
    press(&mut a, KeyCode::Down);
    press(&mut a, KeyCode::Char(' '));
    let out = lines(&mut a);
    assert_eq!(out[0]["dataModelChanged"]["path"], "/a/value");
    assert_eq!(out[0]["dataModelChanged"]["value"], serde_json::json!(["fixed"]));
    // to the Answer key and press it: status answered, then the action with the bound context
    for _ in 0..4 {
        press(&mut a, KeyCode::Down);
    }
    press(&mut a, KeyCode::Enter);
    let out = lines(&mut a);
    assert_eq!(out[0]["dataModelChanged"]["path"], "/a/status");
    let act = &out[1]["action"];
    assert_eq!(act["name"], "feed.answer");
    assert_eq!(act["surfaceId"], "c-options");
    assert_eq!(act["context"]["value"], serde_json::json!(["fixed"]));
}

#[test]
fn options_card_opens_tell_me_mores_field() {
    // bluedoc binds moreText (/a/more) and morePlaceholder on Tell me more: picking it opens the field and the key
    // reads Ask
    let mut a = app(100, 40);
    feed(&mut a, &["header", "options"]);
    a.frame();
    for _ in 0..4 {
        press(&mut a, KeyCode::Down);
    }
    press(&mut a, KeyCode::Char(' '));
    let out = lines(&mut a);
    assert_eq!(out[0]["dataModelChanged"]["value"], serde_json::json!(["more"]), "{out:?}");
    let text = a.frame().plain();
    assert!(text.contains("What should the agent explain?"), "the field opens:\n{text}");
    assert!(text.contains(" Ask "), "the key reads Ask:\n{text}");
}

#[test]
fn questions_card_draws_each_question() {
    let mut a = app(100, 50);
    feed(&mut a, &["header", "questions"]);
    a.frame();
    snapshot("questions", &mut a);
}

#[test]
fn steps_card_picks_a_segment_and_types_the_address() {
    let mut a = app(100, 34);
    feed(&mut a, &["header", "steps"]);
    a.frame();
    snapshot("steps", &mut a);
    // first focusable: step 1's segments; Space picks Done
    press(&mut a, KeyCode::Char(' '));
    let out = lines(&mut a);
    assert_eq!(out[0]["dataModelChanged"]["path"], "/a/key/pick");
    assert_eq!(out[0]["dataModelChanged"]["value"], "done");
    // Tab twice: step 2's segments, then its field; typing edits through the binding
    press(&mut a, KeyCode::Tab);
    press(&mut a, KeyCode::Tab);
    press(&mut a, KeyCode::Enter);
    typed(&mut a, "wh1");
    let out = lines(&mut a);
    let last = &out.last().unwrap()["dataModelChanged"];
    assert_eq!(last["path"], "/a/listen/value");
    assert_eq!(last["value"], "wh1");
}

#[test]
fn goahead_card_presses_go() {
    let mut a = app(100, 34);
    feed(&mut a, &["header", "goahead"]);
    a.frame();
    snapshot("goahead", &mut a);
    // the focus starts on Go, the card's first answer (not the code block's Copy)
    press(&mut a, KeyCode::Enter);
    let out = lines(&mut a);
    let act = &out.iter().find(|l| l.get("action").is_some()).expect("Go's action")["action"];
    assert_eq!(act["name"], "feed.go");
    assert_eq!(act["context"]["item"], "c-goahead");
}

#[test]
fn claim_card_takes_a_pasted_file() {
    let mut a = app(100, 34);
    feed(&mut a, &["header", "claim"]);
    a.frame();
    snapshot("claim", &mut a);
    let shot = std::env::temp_dir().join("hz-claim-shot.png");
    std::fs::write(&shot, b"png").unwrap();
    // segments, then the drop zone
    press(&mut a, KeyCode::Tab);
    a.paste(&shot.to_string_lossy());
    a.frame();
    let out = lines(&mut a);
    let act = &out.iter().find(|l| l.get("action").is_some()).expect("files action")["action"];
    assert_eq!(act["name"], "feed.files");
    assert_eq!(act["context"]["files"][0]["name"], "hz-claim-shot.png");
    assert_eq!(act["context"]["files"][0]["type"], "image/png");
    assert_eq!(act["context"]["files"][0]["size"], 3);
}

#[test]
fn quote_card_draws() {
    let mut a = app(100, 30);
    feed(&mut a, &["header", "quote"]);
    a.frame();
    snapshot("quote", &mut a);
}

#[test]
fn composer_sends_the_draft() {
    let mut a = app(100, 20);
    feed(&mut a, &["header", "compose"]);
    a.frame();
    snapshot("compose", &mut a);
    // the draft field: Enter edits it; then Send
    press(&mut a, KeyCode::Enter);
    typed(&mut a, "ship it");
    press(&mut a, KeyCode::Tab);
    press(&mut a, KeyCode::Enter);
    let out = lines(&mut a);
    let act = &out.iter().find(|l| l.get("action").is_some()).expect("send action")["action"];
    assert_eq!(act["name"], "feed.send");
    assert_eq!(act["context"]["text"], "ship it");
}

#[test]
fn enter_on_an_option_answers_the_question() {
    let mut a = app(100, 50);
    feed(&mut a, &["header", "questions"]);
    a.frame();
    // the focus starts on question 1's recommended option, already picked; the key bar says "Enter answer"
    press(&mut a, KeyCode::Enter);
    let out = lines(&mut a);
    assert_eq!(out[0]["dataModelChanged"]["path"], "/a/keep/status");
    assert_eq!(out[0]["dataModelChanged"]["value"], "answered");
    let act = &out[1]["action"];
    assert_eq!(act["name"], "feed.answer");
    assert_eq!(act["context"]["question"], "keep");
    assert_eq!(act["context"]["value"], serde_json::json!(["higher"]));
    // the answered question takes no more input, so the focus moved on to question 2; on an option not picked yet,
    // Enter picks it and answers with it
    press(&mut a, KeyCode::Down);
    press(&mut a, KeyCode::Enter);
    let out = lines(&mut a);
    assert_eq!(out[0]["dataModelChanged"]["value"], serde_json::json!(["silent"]));
    assert_eq!(out.last().unwrap()["action"]["context"]["value"], serde_json::json!(["silent"]));
}
