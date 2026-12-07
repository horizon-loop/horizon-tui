//! Question `submitLabel`: the send key's label and the key bar's Enter read it (Send answer without one), and Ask
//! wins while Tell me more is the pick.
//!
//! The prop arrives in HorizonUI's catalog 0.4.14. Until horizon-a2ui-core vendors that catalog, these tests add it
//! to the vendored catalog's Question, as the new catalog declares it (a DynamicString, like `title`).

use std::sync::Arc;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use horizon_a2ui_core::processor::MessageProcessor;
use horizon_a2ui_core::{Catalog, ValidationConfig};
use horizon_a2ui_tui::app::{App, Look, Opts};
use horizon_tui::color::{Depth, Scheme};
use horizon_tui::theme::Tok;
use serde_json::{Value, json};

const CATALOG: &str = "https://horizonui.dev/a2ui/v1/catalog.json";

fn catalog_with_submit_label() -> Arc<Catalog> {
    let mut doc = Catalog::horizon().document.clone();
    fn add(v: &mut Value) -> bool {
        if let Some(props) = v.get_mut("properties").and_then(Value::as_object_mut)
            && let Some(title) = props.get("title").cloned()
            && props.contains_key("otherText")
        {
            props.insert("submitLabel".into(), title);
            return true;
        }
        match v {
            Value::Object(o) => o.values_mut().any(add),
            Value::Array(a) => a.iter_mut().any(add),
            _ => false,
        }
    }
    assert!(add(&mut doc["components"]["Question"]), "Question declares title and otherText");
    Arc::new(Catalog::from_json(&doc).unwrap())
}

fn app(w: i32, label: Option<Value>, data: Value) -> App {
    let look =
        Look { scheme: Scheme::Dark, depth: Depth::TrueColor, base: Tok::Canvas.value(Scheme::Dark).rgb, round: false };
    let mut a = App::new(w, 30, look, Opts { data_changes: true, ..Opts::default() });
    a.processor = MessageProcessor::new([Catalog::basic(), catalog_with_submit_label()])
        .with_validation(ValidationConfig::STRICT);
    let mut q = json!({
        "id": "root", "component": "Question", "title": "Where should notes live?",
        "options": [{"id": "sqlite", "label": "SQLite", "recommended": true}, {"id": "json", "label": "JSON files"}],
        "allowMore": true, "value": {"@path": "/a/value"}, "moreText": {"@path": "/a/more"},
        "onSubmit": {"event": {"name": "feed.answer", "context": {"value": {"@path": "/a/value"}}}}
    });
    if let Some(l) = label {
        q["submitLabel"] = l;
    }
    for m in [
        json!({"version": "1.0", "createSurface": {"surfaceId": "q", "catalogId": CATALOG}}),
        json!({"version": "1.0", "updateComponents": {"surfaceId": "q", "components": [q]}}),
        json!({"version": "1.0", "updateDataModel": {"surfaceId": "q", "path": "/", "value": data}}),
    ] {
        a.line(&m.to_string());
    }
    a.frame();
    assert!(a.out.is_empty(), "the card validates strictly: {:?}", a.out);
    a
}

fn shown(a: &mut App) -> Vec<String> {
    a.frame().plain().lines().map(str::to_owned).collect()
}

/// The send key's row (the key in half-block caps) and the key bar.
fn key_and_bar(a: &mut App) -> (String, String) {
    let lines = shown(a);
    let key = lines.iter().find(|l| l.contains("Nothing") || l.contains("picked ·")).cloned().unwrap_or_default();
    (key, lines.last().cloned().unwrap_or_default())
}

/// Every row inside the card ends at its right border.
fn inside(a: &mut App) {
    let lines = shown(a);
    let right = lines.iter().find_map(|l| l.chars().position(|c| c == '╮')).unwrap();
    for l in lines.iter().filter(|l| l.starts_with(" │")) {
        assert_eq!(l.chars().nth(right), Some('│'), "a line runs past the card:\n{}", lines.join("\n"));
    }
}

#[test]
fn without_submit_label_the_key_reads_send_answer() {
    for w in [100, 66, 44] {
        let mut a = app(w, None, json!({"a": {"value": [], "more": ""}}));
        let (key, bar) = key_and_bar(&mut a);
        assert!(key.contains("▐ Send answer ▌"), "at {w}: {key}\n{}", shown(&mut a).join("\n"));
        // at 44 the bar drops keys from the end, Enter among them (the narrow rule)
        assert!(w == 44 || bar.contains("▐Enter▌ send answer"), "at {w}: {bar}");
        inside(&mut a);
    }
}

#[test]
fn submit_label_names_the_key_literal_or_bound() {
    let mut a = app(66, Some(json!("Push it")), json!({"a": {"value": [], "more": ""}}));
    let (key, bar) = key_and_bar(&mut a);
    assert!(key.contains("▐ Push it ▌"), "{key}");
    assert!(bar.contains("▐Enter▌ push it"), "{bar}");

    let mut b = app(66, Some(json!({"@path": "/a/label"})), json!({"a": {"value": [], "more": "", "label": "Decide"}}));
    assert!(key_and_bar(&mut b).0.contains("▐ Decide ▌"));
    b.line(
        &json!({"version": "1.0", "updateDataModel": {"surfaceId": "q", "path": "/a/label", "value": "Keep it"}})
            .to_string(),
    );
    assert!(key_and_bar(&mut b).0.contains("▐ Keep it ▌"));
}

#[test]
fn tell_me_more_makes_it_ask_whatever_the_label() {
    let mut a = app(66, Some(json!("Push it")), json!({"a": {"value": [], "more": ""}}));
    for _ in 0..3 {
        a.key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        a.frame();
    }
    a.key(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE));
    let lines = shown(&mut a);
    assert!(lines.iter().any(|l| l.contains("▐ Ask ▌")), "{}", lines.join("\n"));
    assert!(!lines.iter().any(|l| l.contains("Push it")));
    // the field has the typing; Enter keeps the text and moves to the key, which asks
    a.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert!(shown(&mut a).last().unwrap().contains("▐Enter▌ ask"));
}

#[test]
fn a_long_label_takes_at_most_half_the_row() {
    for w in [66, 44] {
        let mut a = app(
            w,
            Some(json!("Send the answer and keep going with the plan")),
            json!({"a": {"value": [], "more": ""}}),
        );
        let (key, _) = key_and_bar(&mut a);
        assert!(key.contains("… ▌"), "at {w}: {key}");
        let cells = key.split('▐').nth(1).unwrap_or_default().chars().count() as i32 + 1;
        assert!(cells <= w / 2, "at {w} the key takes {cells} cells: {key}");
        inside(&mut a);
    }
}
