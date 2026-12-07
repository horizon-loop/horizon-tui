//! Tell me more's own text (Question `moreText`, `morePlaceholder`): picking Tell me more opens a field under its
//! row, typing writes `moreText`, and the send key reads Ask. Without the props a Question behaves as before.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use horizon_a2ui_tui::app::{App, Look, Opts};
use horizon_tui::color::{Depth, Scheme};
use horizon_tui::theme::Tok;
use serde_json::{Value, json};

const CATALOG: &str = "https://horizonui.dev/a2ui/v1/catalog.json";

fn app(w: i32, with_more: bool, data: Value) -> App {
    let look = Look {
        scheme: Scheme::Dark,
        depth: Depth::TrueColor,
        base: Tok::Canvas.value(Scheme::Dark).rgb,
        round: false,
        nerd: false,
    };
    let mut a = App::new(w, 40, look, Opts { data_changes: true, ..Opts::default() });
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
        card_holds(&shown);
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

#[test]
fn the_default_placeholder_is_the_react_renderers() {
    let mut a = app(100, true, json!({"a": {"value": ["more"], "other": "", "more": ""}}));
    a.line(
        &json!({"version": "1.0", "updateComponents": {"surfaceId": "c-more", "components": [{
            "id": "root", "component": "Question", "title": "Where should notes live?",
            "options": [{"id": "sqlite", "label": "SQLite"}], "allowMore": true,
            "value": {"@path": "/a/value"}, "moreText": {"@path": "/a/more"}
        }]}})
        .to_string(),
    );
    assert!(out(&mut a).is_empty());
    assert!(a.frame().plain().contains("What should the agent explain?"));
}

/// Inside the card (its notched fill, ▗▄▖ to ▝▀▘) nothing runs past its right edge, the column of its ▖.
fn card_holds(lines: &[String]) {
    let top = lines.iter().position(|l| l.contains('▖')).expect("a card");
    let right = lines[top].chars().position(|c| c == '▖').unwrap();
    let bottom = top + lines[top..].iter().position(|l| l.contains('▘')).expect("its bottom edge");
    for l in &lines[top + 1..bottom] {
        let past: String = l.chars().skip(right).collect();
        assert!(past.trim().is_empty(), "a line runs past the card's edge:\n{}", lines.join("\n"));
    }
}
