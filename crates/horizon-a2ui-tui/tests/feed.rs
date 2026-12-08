//! The rest of bluedoc's feed: host control lines (focus, notify, status, fold, readOnly, pin, place, copy, marks),
//! card jumps, the new-card notice, and Markdown messages with marks.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use horizon_a2ui_tui::app::{App, Look, Opts};
use horizon_tui::color::{Depth, Scheme};
use horizon_tui::theme::Tok;
use serde_json::{Value, json};

const CATALOG: &str = "https://horizonui.dev/a2ui/v1/catalog.json";

fn app_with(h: i32, opts: Opts) -> App {
    let look = Look {
        scheme: Scheme::Dark,
        depth: Depth::TrueColor,
        base: Tok::Canvas.value(Scheme::Dark).rgb,
        round: true,
        nerd: false,
    };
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
    // the Rex pane's composer surface (bluedoc-panes' COMPOSE_SID)
    ctl(&mut a, json!({"version": "1.0", "pin": {"surfaceId": "_compose", "at": "bottom"}}));
    let text = a.frame().plain();
    // the composer's Send sits on the row with Open in browser (cards' keys read Send answer)
    let send = row_of(&text, "Open in browser").expect("the composer shows");
    assert!(send >= 24, "Send sits just above the key bar:\n{text}");
    // scrolling moves the cards, not the composer
    key(&mut a, KeyCode::PageDown);
    let after = a.frame().plain();
    assert_eq!(row_of(&after, "Open in browser"), Some(send), "{after}");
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

fn lines(a: &mut App) -> Vec<Value> {
    a.out.drain(..).map(|l| serde_json::from_str(&l).unwrap()).collect()
}

fn surface_lines(name: &str) -> Vec<Value> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/feed");
    std::fs::read_to_string(dir.join(format!("{name}.jsonl")))
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

/// An answered go-ahead drops its keys. A2UI's updateComponents only adds or replaces components, so sending the new
/// list onto the shown surface leaves the keys unreachable, and strict validation rejects it: the card stays as it was.
#[test]
fn an_update_that_orphans_components_is_rejected() {
    let mut a = app(40);
    fixture(&mut a, "goahead");
    a.frame();
    let update = surface_lines("goahead-answered").into_iter().find(|m| m.get("updateComponents").is_some()).unwrap();
    ctl(&mut a, update);
    let out = lines(&mut a);
    assert_eq!(out[0]["error"]["code"], "INTEGRITY_ERROR");
    assert_eq!(out[0]["error"]["message"], "Component 'keys' is not reachable from 'root'");
    assert!(a.frame().plain().contains("Not now"), "the card is unchanged");
}

/// The way that works, as bluedoc's web feed does it: deleteSurface, then the card's full messages. The card keeps its
/// place between the others and the focus stays in it.
#[test]
fn a_rebuilt_card_keeps_its_place_and_the_focus() {
    let mut a = app(80);
    for n in ["header", "options", "goahead", "compose"] {
        fixture(&mut a, n);
    }
    ctl(&mut a, json!({"version": "1.0", "focus": {"surfaceId": "c-goahead", "componentId": "go"}}));
    a.frame();
    key(&mut a, KeyCode::Enter);
    assert_eq!(lines(&mut a)[0]["action"]["name"], "feed.go");
    ctl(&mut a, json!({"version": "1.0", "deleteSurface": {"surfaceId": "c-goahead"}}));
    for m in surface_lines("goahead-answered") {
        ctl(&mut a, m);
    }
    assert!(lines(&mut a).is_empty(), "no errors");
    let text = a.frame().plain();
    let (opts, card, compose) = (
        row_of(&text, "Which retry").unwrap(),
        row_of(&text, "Push to coupon").unwrap(),
        row_of(&text, "Message Claude Code").unwrap(),
    );
    assert!(opts < card && card < compose, "the card is back between the others:\n{text}");
    assert!(text.contains("Sent at once") && !text.contains("Not now"), "{text}");
    // the focus stayed in the rebuilt card (its Copy key is all it has left), not back at the top
    key(&mut a, KeyCode::Enter);
    assert_eq!(
        a.tty.last().map(String::as_str),
        Some("\x1b]52;c;Z2l0IHB1c2ggb3JpZ2luIGNvdXBvbi1zaWdub3V0CmdoIHByIGNyZWF0ZSAtLXJldmlld2VyIHNhbQ==\x07")
    );
}

#[test]
fn a_meta_line_puts_the_eyebrow_above_its_card() {
    let mut a = app(30);
    fixture(&mut a, "goahead");
    ctl(
        &mut a,
        json!({"version": "1.0", "meta": {"surfaceId": "c-goahead", "kind": "Go-ahead", "badge": "New", "when": "3 min"}}),
    );
    let text = a.frame().plain();
    let lines: Vec<&str> = text.lines().collect();
    let at = row_of(&text, "GO-AHEAD").expect("the eyebrow shows");
    let eyebrow = lines[at].trim_end();
    assert!(eyebrow.contains("New") && eyebrow.ends_with("3 min"), "{eyebrow:?}");
    assert!(lines[at + 1].contains('▗'), "the card starts right under it:\n{text}");
    // focus and clicks still land on the card's keys, a row lower
    assert!(row_of(&text, "Go").unwrap() > at + 1);
    // an empty meta clears it
    ctl(&mut a, json!({"version": "1.0", "meta": {"surfaceId": "c-goahead"}}));
    assert!(!a.frame().plain().contains("GO-AHEAD"));
}
