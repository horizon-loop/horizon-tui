//! The rest of bluedoc's feed: host control lines (focus, notify, status, fold, readOnly, pin, place, copy, marks),
//! card jumps, the new-card notice, and Markdown messages with marks.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use horizon_a2ui_tui::app::{App, Look, Opts};
use horizon_tui::color::{Depth, Scheme};
use horizon_tui::theme::Tok;
use serde_json::{Value, json};

const CATALOG: &str = "https://horizonui.dev/a2ui/v1/catalog.json";

fn app_with(h: i32, opts: Opts) -> App {
    let look =
        Look { scheme: Scheme::Dark, depth: Depth::TrueColor, base: Tok::Canvas.value(Scheme::Dark).rgb, round: true };
    App::new(100, h, look, opts)
}

fn app(h: i32) -> App {
    app_with(h, Opts { data_changes: true, ..Opts::default() })
}

fn fixture(a: &mut App, name: &str) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/feed");
    for l in std::fs::read_to_string(dir.join(format!("{name}.jsonl"))).unwrap().lines() {
        a.line(l);
    }
}

fn ctl(a: &mut App, v: Value) {
    a.line(&v.to_string());
}

fn key(a: &mut App, code: KeyCode) {
    a.key(KeyEvent::new(code, KeyModifiers::NONE));
    a.frame();
}

fn row_of(text: &str, needle: &str) -> Option<usize> {
    text.lines().position(|l| l.contains(needle))
}

fn message(a: &mut App, id: &str, md: &str) {
    ctl(a, json!({"version": "1.0", "createSurface": {"surfaceId": id, "catalogId": CATALOG}}));
    ctl(
        a,
        json!({"version": "1.0", "updateComponents": {"surfaceId": id, "components": [
            {"id": "root", "component": "Markdown", "source": md}
        ]}}),
    );
}

#[test]
fn pinned_composer_stays_at_the_bottom() {
    let mut a = app(30);
    fixture(&mut a, "compose");
    fixture(&mut a, "options");
    fixture(&mut a, "steps");
    ctl(&mut a, json!({"version": "1.0", "pin": {"surfaceId": "compose", "at": "bottom"}}));
    let text = a.frame().plain();
    let send = row_of(&text, "Send").expect("the composer shows");
    assert!(send >= 24, "Send sits just above the key bar:\n{text}");
    // scrolling moves the cards, not the composer
    key(&mut a, KeyCode::PageDown);
    let after = a.frame().plain();
    assert_eq!(row_of(&after, "Send"), Some(send), "{after}");
    assert_ne!(after, text);
}

#[test]
fn place_orders_and_focus_jumps() {
    let mut a = app(80);
    fixture(&mut a, "options");
    fixture(&mut a, "goahead");
    ctl(&mut a, json!({"version": "1.0", "place": {"surfaceId": "c-goahead", "before": "c-options"}}));
    let text = a.frame().plain();
    assert!(row_of(&text, "Push to coupon").unwrap() < row_of(&text, "Which retry").unwrap(), "{text}");
    ctl(&mut a, json!({"version": "1.0", "focus": {"surfaceId": "c-options", "componentId": "root"}}));
    a.frame();
    key(&mut a, KeyCode::Char(' '));
    let out: Vec<Value> = a.out.drain(..).map(|l| serde_json::from_str(&l).unwrap()).collect();
    assert_eq!(
        out.first().map(|o| &o["dataModelChanged"]["surfaceId"]),
        Some(&json!("c-options")),
        "the focus went to the options card: {out:?}\n{}",
        a.frame().plain()
    );
    // ] and [ move between cards
    key(&mut a, KeyCode::Char('['));
    key(&mut a, KeyCode::Enter);
    let out: Vec<Value> = a.out.drain(..).map(|l| serde_json::from_str(&l).unwrap()).collect();
    assert_eq!(out[0]["action"]["surfaceId"], "c-goahead");
}

#[test]
fn folded_and_read_only_cards() {
    let mut a = app(40);
    fixture(&mut a, "options");
    ctl(&mut a, json!({"version": "1.0", "fold": {"surfaceId": "c-options", "folded": true}}));
    let text = a.frame().plain();
    assert!(text.contains("▸ Which retry policy") && text.contains("Show") && !text.contains("Backoff"), "{text}");
    key(&mut a, KeyCode::Enter);
    assert!(a.frame().plain().contains("Backoff"), "Show unfolds it");
    ctl(&mut a, json!({"version": "1.0", "readOnly": {"surfaceId": "c-options", "readOnly": true}}));
    a.frame();
    key(&mut a, KeyCode::Char(' '));
    assert!(a.out.is_empty(), "a read-only card takes no input: {:?}", a.out);
}

#[test]
fn status_notify_and_copy() {
    let mut a = app(30);
    fixture(&mut a, "options");
    ctl(&mut a, json!({"version": "1.0", "status": {"text": "omp is working · your message lands at its next step"}}));
    assert!(a.frame().plain().contains("omp is working"));
    ctl(&mut a, json!({"version": "1.0", "notify": {"title": "bluedoc", "body": "1 new card"}}));
    ctl(&mut a, json!({"version": "1.0", "copy": {"text": "hi"}}));
    // no bell unless the host asked for it
    assert_eq!(a.tty, vec!["\x1b]9;1 new card\x07", "\x1b]777;notify;bluedoc;1 new card\x07", "\x1b]52;c;aGk=\x07"]);
}

#[test]
fn bell_only_with_the_flag() {
    let mut a = app_with(30, Opts { bell: true, ..Opts::default() });
    ctl(&mut a, json!({"version": "1.0", "notify": {"title": "bluedoc", "body": "1 new card"}}));
    assert_eq!(a.tty, vec!["\x07", "\x1b]9;1 new card\x07", "\x1b]777;notify;bluedoc;1 new card\x07"]);
}

#[test]
fn new_card_below_keeps_the_scroll_and_says_so() {
    let mut a = app(20);
    fixture(&mut a, "options");
    a.frame();
    fixture(&mut a, "steps");
    let text = a.frame().plain();
    assert!(text.contains("1 new card ↓"), "{text}");
    key(&mut a, KeyCode::End);
    assert!(!a.frame().plain().contains("new card"));
}

#[test]
fn marks_in_a_message_are_focusable() {
    let mut a = app(30);
    message(&mut a, "m1", "Two things before I push:\n\n- the coupon merge\n- expired codes");
    ctl(
        &mut a,
        json!({"version": "1.0", "marks": {"surfaceId": "m1", "componentId": "root", "marks": [
            {"id": "c-questions", "text": "Two things before I push"}
        ]}}),
    );
    a.frame();
    key(&mut a, KeyCode::Enter);
    let out: Vec<Value> = a.out.drain(..).map(|l| serde_json::from_str(&l).unwrap()).collect();
    assert_eq!(
        out,
        vec![json!({"version": "1.0", "mark": {"surfaceId": "m1", "componentId": "root", "id": "c-questions"}})]
    );
    let text = a.frame().plain();
    assert!(text.contains("• the coupon merge\n") || text.contains("• the coupon merge "), "{text}");
}
