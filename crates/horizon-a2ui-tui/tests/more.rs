//! Tell me more's own text (Question `moreText`, `morePlaceholder`): picking Tell me more opens a field under its
//! row, typing writes `moreText`, and the send key reads Ask. Without the props a Question behaves as before.
//!
//! The props arrive in HorizonUI's catalog 0.4.13. Until horizon-a2ui-core vendors that catalog, these tests add the
//! two props to the vendored catalog's Question, as the new catalog declares them.

use std::sync::Arc;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use horizon_a2ui_core::processor::MessageProcessor;
use horizon_a2ui_core::{Catalog, ValidationConfig};
use horizon_a2ui_tui::app::{App, Look, Opts};
use horizon_tui::color::{Depth, Scheme};
use horizon_tui::theme::Tok;
use serde_json::{Value, json};

const CATALOG: &str = "https://horizonui.dev/a2ui/v1/catalog.json";

/// The HorizonUI catalog with Question's `moreText` (like `otherText`) and `morePlaceholder` (a string).
fn catalog_with_more() -> Arc<Catalog> {
    let mut doc = Catalog::horizon().document.clone();
    fn add(v: &mut Value) -> bool {
        if let Some(props) = v.get_mut("properties").and_then(Value::as_object_mut)
            && let Some(other) = props.get("otherText").cloned()
        {
            props.insert("moreText".into(), other);
            props.insert("morePlaceholder".into(), json!({"type": "string"}));
            return true;
        }
        match v {
            Value::Object(o) => o.values_mut().any(add),
            Value::Array(a) => a.iter_mut().any(add),
            _ => false,
        }
    }
    assert!(add(&mut doc["components"]["Question"]), "Question declares otherText");
    Arc::new(Catalog::from_json(&doc).unwrap())
}

fn app(w: i32, with_more: bool, data: Value) -> App {
    let look =
        Look { scheme: Scheme::Dark, depth: Depth::TrueColor, base: Tok::Canvas.value(Scheme::Dark).rgb, round: false };
    let mut a = App::new(w, 40, look, Opts { data_changes: true, ..Opts::default() });
    a.processor =
        MessageProcessor::new([Catalog::basic(), catalog_with_more()]).with_validation(ValidationConfig::STRICT);
    let mut q = json!({
        "id": "root", "component": "Question", "title": "Where should notes live?",
        "options": [{"id": "sqlite", "label": "SQLite", "recommended": true}, {"id": "json", "label": "JSON files"}],
        "allowOther": true, "allowMore": true,
        "value": {"@path": "/a/value"}, "otherText": {"@path": "/a/other"},
        "onSubmit": {"event": {"name": "feed.answer", "context": {
            "value": {"@path": "/a/value"}, "other": {"@path": "/a/other"}, "more": {"@path": "/a/more"}}}}
    });
    if with_more {
        q["moreText"] = json!({"@path": "/a/more"});
        q["morePlaceholder"] = json!("What should omp explain?");
    }
    for m in [
        json!({"version": "1.0", "createSurface": {"surfaceId": "c-more", "catalogId": CATALOG}}),
        json!({"version": "1.0", "updateComponents": {"surfaceId": "c-more", "components": [q]}}),
        json!({"version": "1.0", "updateDataModel": {"surfaceId": "c-more", "path": "/", "value": data}}),
    ] {
        a.line(&m.to_string());
    }
    a.frame();
    assert!(a.out.is_empty(), "the card validates strictly: {:?}", a.out);
    a
}

fn key(a: &mut App, code: KeyCode) {
    a.key(KeyEvent::new(code, KeyModifiers::NONE));
    a.frame();
}

fn out(a: &mut App) -> Vec<Value> {
    a.out.drain(..).map(|l| serde_json::from_str(&l).unwrap()).collect()
}

fn lines(a: &mut App) -> Vec<String> {
    a.frame().plain().lines().map(str::to_owned).collect()
}

#[test]
fn picking_tell_me_more_opens_its_field_and_the_key_asks() {
    let mut a = app(100, true, json!({"a": {"value": [], "other": "", "more": ""}}));
    // options, Other, then Tell me more
    for _ in 0..3 {
        key(&mut a, KeyCode::Down);
    }
    key(&mut a, KeyCode::Char(' '));
    assert_eq!(
        out(&mut a)[0]["dataModelChanged"],
        json!({"surfaceId": "c-more", "path": "/a/value", "value": ["more"]})
    );
    let shown = lines(&mut a);
    let more = shown.iter().position(|l| l.contains("Tell me more")).unwrap();
    let field = shown.iter().position(|l| l.contains("What should omp explain?")).expect("the field opened");
    assert!(field > more, "the field is under the Tell me more row:\n{}", shown.join("\n"));
    assert!(shown.iter().any(|l| l.contains("▐ Ask ▌")), "the key reads Ask:\n{}", shown.join("\n"));
    // the field takes the typing at once, through moreText's binding
    for c in "How slow?".chars() {
        key(&mut a, KeyCode::Char(c));
    }
    let edits = out(&mut a);
    assert_eq!(
        edits.last().unwrap()["dataModelChanged"],
        json!({"surfaceId": "c-more", "path": "/a/more", "value": "How slow?"})
    );
    // Enter keeps the text and moves to Ask; Enter asks
    key(&mut a, KeyCode::Enter);
    assert!(lines(&mut a).last().unwrap().contains("▐Enter▌ ask"));
    key(&mut a, KeyCode::Enter);
    let act = &out(&mut a)[0]["action"];
    assert_eq!(act["name"], "feed.answer");
    assert_eq!(act["context"], json!({"value": ["more"], "other": "", "more": "How slow?"}));
}

#[test]
fn the_more_field_fits_at_100_66_and_44_columns() {
    let data = json!({"a": {"value": ["more"], "other": "", "more": "How much slower is search with JSON files at 5,000 notes?"}});
    for w in [100, 66, 44] {
        let mut a = app(w, true, data.clone());
        let shown = lines(&mut a);
        let text = shown.join("\n");
        let right = shown.iter().find_map(|l| l.chars().position(|c| c == '╮')).unwrap();
        for l in shown.iter().filter(|l| l.starts_with(" │")) {
            assert_eq!(l.chars().nth(right), Some('│'), "a line runs past the card at {w}:\n{text}");
        }
        assert!(shown.iter().any(|l| l.contains("How much slower")), "the text shows at {w}:\n{text}");
        assert!(text.contains("▐ Ask ▌") && text.contains("Tell me more"), "at {w}:\n{text}");
    }
}

#[test]
fn without_more_text_tell_me_more_answers_as_before() {
    let mut a = app(100, false, json!({"a": {"value": [], "other": ""}}));
    for _ in 0..3 {
        key(&mut a, KeyCode::Down);
    }
    key(&mut a, KeyCode::Enter);
    let o = out(&mut a);
    assert_eq!(o[0]["dataModelChanged"]["value"], json!(["more"]));
    assert_eq!(o[1]["action"]["name"], "feed.answer", "Enter on Tell me more answers at once: {o:?}");
    assert!(!a.frame().plain().contains("What should omp explain?"));
}
