//! Text that arrives together: a paste, or keys from one read (`rex send`, a fast typist over ssh). The main loop
//! handles every event of a read before it draws, so these feed the app with no frame between: each character must
//! add to the value as it is by then, not to the value the last frame drew.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use horizon_a2ui_tui::app::{App, Look, Opts};
use horizon_tui::color::{Depth, Scheme};
use horizon_tui::theme::Tok;
use serde_json::{Value, json};

const CATALOG: &str = "https://horizonui.dev/a2ui/v1/catalog.json";

fn app(components: Value, data: Value) -> App {
    let look = Look {
        scheme: Scheme::Dark,
        depth: Depth::TrueColor,
        base: Tok::Canvas.value(Scheme::Dark).rgb,
        round: true,
        nerd: false,
    };
    let mut a = App::new(80, 40, look, Opts { data_changes: true, ..Opts::default() });
    for m in [
        json!({"version": "1.0", "createSurface": {"surfaceId": "s", "catalogId": CATALOG}}),
        json!({"version": "1.0", "updateComponents": {"surfaceId": "s", "components": components}}),
        json!({"version": "1.0", "updateDataModel": {"surfaceId": "s", "path": "/", "value": data}}),
    ] {
        a.line(&m.to_string());
    }
    a.frame();
    assert!(a.out.is_empty(), "the surface validates: {:?}", a.out);
    a
}

/// One key, then a frame: setting up, the way a person types.
fn key(a: &mut App, code: KeyCode) {
    a.key(KeyEvent::new(code, KeyModifiers::NONE));
    a.frame();
}

/// Keys from one read: no frame between them.
fn burst(a: &mut App, text: &str) {
    for c in text.chars() {
        a.key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
    }
}

/// The last value written at `path`.
fn last(a: &mut App, path: &str) -> Value {
    let lines: Vec<Value> = a.out.drain(..).map(|l| serde_json::from_str(&l).unwrap()).collect();
    lines
        .iter()
        .rev()
        .find_map(|l| l.get("dataModelChanged").filter(|d| d["path"] == path).map(|d| d["value"].clone()))
        .unwrap_or_else(|| panic!("nothing written at {path}: {lines:?}"))
}

fn fields() -> Value {
    json!([
        {"id": "root", "component": "Column", "children": ["name", "note"]},
        {"id": "name", "component": "TextField", "label": "Name", "value": {"@path": "/f/name"}},
        {"id": "note", "component": "TextArea", "value": {"@path": "/f/note"}}
    ])
}

#[test]
fn a_text_field_takes_a_burst_and_a_paste_whole() {
    let mut a = app(fields(), json!({"f": {"name": "", "note": ""}}));
    key(&mut a, KeyCode::Enter); // starts editing the focused field
    burst(&mut a, "hello");
    a.paste(" there");
    burst(&mut a, "!");
    assert_eq!(last(&mut a, "/f/name"), "hello there!");
    assert!(a.frame().plain().contains("hello there!"));
}

#[test]
fn a_text_area_takes_a_paste_with_lines_then_a_burst() {
    let mut a = app(fields(), json!({"f": {"name": "", "note": "Seen: "}}));
    key(&mut a, KeyCode::Tab);
    a.paste("one\ntwo");
    burst(&mut a, " three");
    assert_eq!(last(&mut a, "/f/note"), "Seen: one\ntwo three");
}

fn question() -> Value {
    json!([{
        "id": "root", "component": "Question", "title": "Where should notes live?",
        "options": [{"id": "sqlite", "label": "SQLite"}, {"id": "json", "label": "JSON files"}],
        "allowOther": true, "allowMore": true,
        "value": {"@path": "/a/value"}, "otherText": {"@path": "/a/other"}, "moreText": {"@path": "/a/more"},
        "onSubmit": {"event": {"name": "feed.answer", "context": {"value": {"@path": "/a/value"}}}}
    }])
}

#[test]
fn other_takes_a_paste_then_a_burst() {
    let mut a = app(question(), json!({"a": {"value": [], "other": "", "more": ""}}));
    a.paste("Plain");
    burst(&mut a, " text files");
    assert_eq!(last(&mut a, "/a/other"), "Plain text files");
    a.frame();
    assert_eq!(a.out.len(), 0);
}

#[test]
fn tell_me_more_takes_a_burst_then_a_paste() {
    let mut a = app(question(), json!({"a": {"value": [], "other": "", "more": ""}}));
    for _ in 0..3 {
        key(&mut a, KeyCode::Down);
    }
    key(&mut a, KeyCode::Char(' ')); // picks Tell me more: its field opens and takes the typing
    burst(&mut a, "How slow");
    a.paste(" at 5,000 notes?");
    assert_eq!(last(&mut a, "/a/more"), "How slow at 5,000 notes?");
}
