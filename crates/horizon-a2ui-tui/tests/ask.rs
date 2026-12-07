//! Point and ask: `?` on the focused element or ask mode and a click open the ask field; Enter writes one `ask`
//! line naming the element as bluedoc's web feed does; the host moves the marker with `askState`.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use horizon_a2ui_tui::app::{App, Look, Opts};
use horizon_tui::color::{Depth, Scheme};
use horizon_tui::theme::Tok;
use serde_json::{Value, json};

fn app(asks: bool, names: &[&str]) -> App {
    let look = Look {
        scheme: Scheme::Dark,
        depth: Depth::TrueColor,
        base: Tok::Canvas.value(Scheme::Dark).rgb,
        round: true,
        nerd: false,
    };
    let mut a = App::new(100, 34, look, Opts { asks, ..Opts::default() });
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/feed");
    for name in names {
        for l in std::fs::read_to_string(dir.join(format!("{name}.jsonl"))).unwrap().lines() {
            a.line(l);
        }
    }
    a.frame();
    a
}

fn key(a: &mut App, code: KeyCode, mods: KeyModifiers) {
    a.key(KeyEvent::new(code, mods));
    a.frame();
}

fn typed(a: &mut App, text: &str) {
    for c in text.chars() {
        key(a, KeyCode::Char(c), KeyModifiers::NONE);
    }
}

fn out(a: &mut App) -> Vec<Value> {
    a.out.drain(..).map(|l| serde_json::from_str(&l).unwrap()).collect()
}

/// Tabs until the focused element's label shows `label` in the key bar's ask target; returns when the ask field
/// opened on it.
fn focus_button(a: &mut App, label: &str) {
    for _ in 0..20 {
        key(a, KeyCode::Char('?'), KeyModifiers::NONE);
        let shown = a.frame().plain();
        if shown.contains(&format!("Ask about Button: {label}")) {
            return;
        }
        key(a, KeyCode::Esc, KeyModifiers::NONE);
        key(a, KeyCode::Tab, KeyModifiers::NONE);
    }
    panic!("never reached the {label} button");
}

#[test]
fn question_mark_asks_about_the_focused_button() {
    let mut a = app(true, &["goahead"]);
    focus_button(&mut a, "Go");
    typed(&mut a, "Does it push the release tag too?");
    key(&mut a, KeyCode::Enter, KeyModifiers::NONE);
    let lines = out(&mut a);
    assert_eq!(
        lines,
        vec![json!({"version": "1.0", "ask": {
            "surfaceId": "c-goahead", "componentId": "go", "type": "Button",
            "label": "Button: Go", "text": "Does it push the release tag too?"
        }})]
    );
    assert!(a.frame().plain().contains("? asked"), "the asked marker shows at once");
    a.line(
        &json!({"version": "1.0", "askState": {"surfaceId": "c-goahead", "componentId": "go", "state": "answered"}})
            .to_string(),
    );
    let shown = a.frame().plain();
    assert!(shown.contains("✓ answered") && !shown.contains("? asked"), "the host moved the marker:\n{shown}");
}

#[test]
fn ask_mode_and_a_click_ask_about_an_option() {
    let mut a = app(true, &["options"]);
    key(&mut a, KeyCode::Char('A'), KeyModifiers::SHIFT);
    let screen = a.frame();
    assert!(screen.plain().contains("Ask mode"));
    // click the "Fixed 1 s, 5 tries" row
    let (x, y) = screen
        .plain()
        .lines()
        .enumerate()
        .find_map(|(y, l)| l.find("Fixed 1 s").map(|x| (l[..x].chars().count() as u16, y as u16)))
        .expect("the option is on screen");
    a.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: x,
        row: y,
        modifiers: KeyModifiers::NONE,
    });
    assert!(a.frame().plain().contains("Ask about Option: Fixed 1 s, 5 tries"));
    typed(&mut a, "why 5?");
    key(&mut a, KeyCode::Enter, KeyModifiers::NONE);
    let lines = out(&mut a);
    let ask = &lines[0]["ask"];
    assert_eq!(ask["surfaceId"], "c-options");
    assert_eq!(ask["componentId"], "root");
    assert_eq!(ask["type"], "Question");
    assert_eq!(ask["value"], "fixed");
    assert_eq!(ask["label"], "Option: Fixed 1 s, 5 tries");
    assert_eq!(ask["text"], "why 5?");
}

#[test]
fn escape_cancels_and_asks_stay_off_without_the_flag() {
    let mut a = app(true, &["goahead"]);
    key(&mut a, KeyCode::Char('?'), KeyModifiers::NONE);
    typed(&mut a, "never mind");
    key(&mut a, KeyCode::Esc, KeyModifiers::NONE);
    assert!(out(&mut a).is_empty());
    assert!(!a.frame().plain().contains("Ask about"));

    let mut off = app(false, &["goahead"]);
    key(&mut off, KeyCode::Char('?'), KeyModifiers::NONE);
    assert!(!off.frame().plain().contains("Ask about"));
}

fn mouse(a: &mut App, kind: MouseEventKind, (x, y): (u16, u16), modifiers: KeyModifiers) {
    a.mouse(MouseEvent { kind, column: x, row: y, modifiers });
    a.frame();
}

/// Where `text` starts on screen.
fn at(a: &mut App, text: &str) -> (u16, u16) {
    let shown = a.frame().plain();
    shown
        .lines()
        .enumerate()
        .find_map(|(y, l)| l.find(text).map(|x| (l[..x].chars().count() as u16, y as u16)))
        .unwrap_or_else(|| panic!("{text:?} is on screen:\n{shown}"))
}

#[test]
fn option_click_asks_about_what_it_lands_on() {
    for held in [KeyModifiers::ALT, KeyModifiers::CONTROL] {
        let mut a = app(true, &["options"]);
        let p = at(&mut a, "Fixed 1 s");
        mouse(&mut a, MouseEventKind::Down(MouseButton::Left), p, held);
        assert!(a.frame().plain().contains("Ask about Option: Fixed 1 s, 5 tries"), "{held:?}");
        assert!(out(&mut a).is_empty(), "the click picked nothing");
        typed(&mut a, "why five?");
        key(&mut a, KeyCode::Enter, KeyModifiers::NONE);
        let lines = out(&mut a);
        assert_eq!(lines[0]["ask"]["value"], "fixed");
        assert_eq!(lines[0]["ask"]["text"], "why five?");
    }
}

#[test]
fn holding_option_over_an_element_shows_what_a_click_asks_and_the_help_pointer() {
    let mut a = app(true, &["goahead"]);
    let p = at(&mut a, "Not now");
    mouse(&mut a, MouseEventKind::Moved, p, KeyModifiers::ALT);
    let shown = a.frame().plain();
    assert!(
        shown.lines().last().unwrap().contains("⌥ click") && shown.contains("asks about Button: Not now"),
        "{shown}"
    );
    assert_eq!(a.tty, vec!["\x1b]22;help\x07"], "the pointer takes the help shape once");
    mouse(&mut a, MouseEventKind::Moved, (p.0 + 1, p.1), KeyModifiers::ALT);
    assert_eq!(a.tty.len(), 1, "no repeat while it stays");
    // ⌥ released: the highlight goes and the pointer comes back
    mouse(&mut a, MouseEventKind::Moved, p, KeyModifiers::NONE);
    assert!(!a.frame().plain().contains("⌥ click"));
    assert_eq!(a.tty, vec!["\x1b]22;help\x07", "\x1b]22;default\x07"]);
}

#[test]
fn ask_mode_takes_the_help_pointer_and_modifier_clicks_need_the_flag() {
    let mut a = app(true, &["options"]);
    key(&mut a, KeyCode::Char('A'), KeyModifiers::SHIFT);
    assert_eq!(a.tty, vec!["\x1b]22;help\x07"]);
    key(&mut a, KeyCode::Esc, KeyModifiers::NONE);
    assert_eq!(a.tty, vec!["\x1b]22;help\x07", "\x1b]22;default\x07"]);

    // without --asks a ⌥-click is a plain click and the pointer is never touched
    let mut off = app(false, &["options"]);
    let p = at(&mut off, "Fixed 1 s");
    mouse(&mut off, MouseEventKind::Moved, p, KeyModifiers::ALT);
    mouse(&mut off, MouseEventKind::Down(MouseButton::Left), p, KeyModifiers::ALT);
    assert!(!off.frame().plain().contains("Ask about"));
    assert!(off.tty.is_empty());
    assert!(off.frame().plain().contains("◉  Fixed 1 s"), "it picked the option");
}

#[test]
fn the_key_bar_names_option_click_with_asks_only() {
    let mut a = app(true, &["goahead"]);
    let bar = a.frame().plain().lines().last().unwrap().to_owned();
    assert!(bar.contains("⌥click\u{e0b4} ask about it"), "{bar}");
    let mut off = app(false, &["goahead"]);
    assert!(!off.frame().plain().contains("⌥click"));
}
