//! The host contract: A2UI in, actions and edits out, strict validation, bluedoc's extras only by flag.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use horizon_a2ui_tui::app::{App, Look, Opts};
use horizon_tui::color::{Depth, Scheme};
use horizon_tui::theme::Tok;
use serde_json::{Value, json};

const CATALOG: &str = "https://horizonui.dev/a2ui/v1/catalog.json";

fn app(opts: Opts) -> App {
    let look = Look {
        scheme: Scheme::Dark,
        depth: Depth::TrueColor,
        base: Tok::Canvas.value(Scheme::Dark).rgb,
        round: true,
        nerd: false,
    };
    App::new(80, 24, look, opts)
}

fn form(a: &mut App) {
    let msgs = [
        json!({"version": "1.0", "createSurface": {"surfaceId": "s", "catalogId": CATALOG}}),
        json!({"version": "1.0", "updateComponents": {"surfaceId": "s", "components": [
            {"id": "root", "component": "Column", "children": ["name", "go"]},
            {"id": "name", "component": "TextField", "label": "Name", "value": {"@path": "/name"}},
            {"id": "go", "component": "Button", "label": "Go", "variant": "primary",
             "action": {"event": {"name": "submit", "context": {"name": {"@path": "/name"}}}}}
        ]}}),
        json!({"version": "1.0", "updateDataModel": {"surfaceId": "s", "path": "/", "value": {"name": ""}}}),
    ];
    for m in msgs {
        a.line(&m.to_string());
    }
    a.frame();
}

fn key(a: &mut App, code: KeyCode) {
    a.key(KeyEvent::new(code, KeyModifiers::NONE));
    a.frame();
}

fn out(a: &mut App) -> Vec<Value> {
    a.out.drain(..).map(|l| serde_json::from_str(&l).unwrap()).collect()
}

#[test]
fn typed_value_reaches_the_action_context() {
    let mut a = app(Opts::default());
    form(&mut a);
    key(&mut a, KeyCode::Enter); // edit the focused field
    for c in "Ada".chars() {
        key(&mut a, KeyCode::Char(c));
    }
    key(&mut a, KeyCode::Enter); // keeps the value and moves on to Go
    key(&mut a, KeyCode::Enter); // presses Go
    let lines = out(&mut a);
    assert_eq!(lines.len(), 1, "without --data-changes only the action goes out: {lines:?}");
    assert_eq!(lines[0]["version"], "1.0");
    assert_eq!(lines[0]["action"]["name"], "submit");
    assert_eq!(lines[0]["action"]["sourceComponentId"], "go");
    assert_eq!(lines[0]["action"]["context"]["name"], "Ada");
}

#[test]
fn data_changes_and_close_only_with_the_flag() {
    let mut a = app(Opts { data_changes: true, ..Opts::default() });
    form(&mut a);
    key(&mut a, KeyCode::Enter);
    key(&mut a, KeyCode::Char('x'));
    let lines = out(&mut a);
    assert_eq!(lines[0]["dataModelChanged"], json!({"surfaceId": "s", "path": "/name", "value": "x"}));
    key(&mut a, KeyCode::Esc);
    key(&mut a, KeyCode::Char('q'));
    assert!(a.quit);
    assert_eq!(out(&mut a), vec![json!({"version": "1.0", "close": {}})]);
}

#[test]
fn invalid_messages_are_reported_and_change_nothing() {
    let mut a = app(Opts::default());
    form(&mut a);
    // strict: an unknown property is rejected
    a.line(
        &json!({"version": "1.0", "updateComponents": {"surfaceId": "s", "components": [
            {"id": "go", "component": "Button", "label": "Go", "sparkle": true,
             "action": {"event": {"name": "submit", "context": {}}}}
        ]}})
        .to_string(),
    );
    a.line("{not json");
    let lines = out(&mut a);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines.iter().all(|l| l.get("error").is_some()), "{lines:?}");
    assert!(a.frame().plain().contains("Go"));
}

#[test]
fn deleted_surfaces_leave_the_pane() {
    let mut a = app(Opts::default());
    form(&mut a);
    assert!(a.frame().plain().contains("Name"));
    a.line(&json!({"version": "1.0", "deleteSurface": {"surfaceId": "s"}}).to_string());
    assert!(!a.frame().plain().contains("Name"));
}

#[test]
fn with_stdout_a_terminal_lines_go_to_the_status_line() {
    let mut a = app(Opts { stdout_is_tty: true, ..Opts::default() });
    form(&mut a);
    key(&mut a, KeyCode::Tab);
    key(&mut a, KeyCode::Enter);
    assert!(a.out.is_empty());
    assert!(a.frame().plain().contains("\"action\""));
}

#[test]
fn narrow_rows_stack_into_a_column() {
    let mut a = app(Opts::default());
    a.resize(40, 20);
    a.line(&json!({"version": "1.0", "createSurface": {"surfaceId": "r", "catalogId": CATALOG}}).to_string());
    a.line(
        &json!({"version": "1.0", "updateComponents": {"surfaceId": "r", "components": [
            {"id": "root", "component": "Row", "children": ["t", "a", "b"]},
            {"id": "t", "component": "Text", "text": "A line of text that wants room", "weight": 1},
            {"id": "a", "component": "Button", "label": "Approve", "action": {"event": {"name": "a", "context": {}}}},
            {"id": "b", "component": "Button", "label": "Reject", "action": {"event": {"name": "b", "context": {}}}}
        ]}})
        .to_string(),
    );
    let text = a.frame().plain();
    let row = |s: &str| text.lines().position(|l| l.contains(s)).unwrap();
    assert!(row("Approve") > row("A line"), "the buttons go under the text:\n{text}");
    assert!(row("Reject") > row("Approve"), "each on its own row:\n{text}");
}
