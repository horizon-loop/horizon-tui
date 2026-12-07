//! A narrow pane (66 columns, as bluedoc's feed design draws it): nothing runs past a border, the key bar never
//! overlaps, a step's text keeps its line, and chips wrap as a row.

use horizon_a2ui_tui::app::{App, Look, Opts};
use horizon_tui::color::{Depth, Scheme};
use horizon_tui::theme::Tok;

/// The pane's text at `w` columns, half-block caps so every glyph reads plainly.
fn pane(w: i32, names: &[&str]) -> Vec<String> {
    pane_with(w, names, &[])
}

/// The pane after `extra` host lines (askState and the like).
fn pane_with(w: i32, names: &[&str], extra: &[String]) -> Vec<String> {
    let look = Look {
        scheme: Scheme::Dark,
        depth: Depth::TrueColor,
        base: Tok::Canvas.value(Scheme::Dark).rgb,
        round: false,
        nerd: false,
    };
    let mut a = App::new(w, 60, look, Opts { data_changes: true, asks: true, ..Opts::default() });
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/feed");
    for n in names {
        for l in std::fs::read_to_string(dir.join(format!("{n}.jsonl"))).unwrap().lines() {
            a.line(l);
        }
    }
    for l in extra {
        a.line(l);
    }
    a.frame();
    a.frame().plain().lines().map(str::to_owned).collect()
}

fn ask_state(surface: &str, component: &str, value: Option<&str>, state: &str) -> String {
    let mut body = serde_json::json!({"surfaceId": surface, "componentId": component, "state": state});
    if let Some(v) = value {
        body["value"] = v.into();
    }
    serde_json::json!({"version": "1.0", "askState": body}).to_string()
}

const STATES: [(&str, &str); 2] = [("sent", "? sent"), ("answered", "✓ answered")];

/// Every word in `words` shows whole on some line, and so does the marker: nothing drew over anything.
fn all_whole(lines: &[String], words: &[&str], marker: &str) {
    let text = lines.join("\n");
    for wd in words.iter().chain([&marker]) {
        assert!(text.contains(wd), "{wd:?} is cut or drawn over:\n{text}");
    }
}

#[test]
fn a_marker_on_a_button_takes_its_own_room() {
    for w in [66, 44] {
        for (state, marker) in STATES {
            let lines = pane_with(w, &["goahead"], &[ask_state("c-goahead", "notnow", None, state)]);
            all_whole(&lines, &["▶ Go", "Not now", "✎ Change"], marker);
            let row = lines.iter().find(|l| l.contains("Not now")).unwrap();
            assert!(row.contains(&format!("Not now ▌ ▐{marker}▌")), "the marker follows its button at {w}: {row}");
            borders_hold(&lines);
        }
    }
}

#[test]
fn a_marker_on_a_segment_takes_its_own_room() {
    for w in [66, 44] {
        for (state, marker) in STATES {
            let lines = pane_with(w, &["steps"], &[ask_state("c-steps", "p_key", Some("notyet"), state)]);
            all_whole(&lines, &["✓ Done", "◶ Not yet", "⊘ Can't", "PAYCO_SANDBOX_KEY"], marker);
            borders_hold(&lines);
        }
    }
}

#[test]
fn a_marker_on_an_option_keeps_the_row_inside_its_outline() {
    for w in [66, 44] {
        for (state, marker) in STATES {
            let lines = pane_with(w, &["options"], &[ask_state("c-options", "root", Some("fixed"), state)]);
            let row = lines.iter().find(|l| l.contains("○  Fixed")).unwrap_or_else(|| panic!("{}", lines.join("\n")));
            assert!(row.contains(marker) && row.contains('▾'), "at {w}: {row}");
            assert!(row.find(marker).unwrap() < row.find('▾').unwrap(), "the marker sits before ▾ at {w}: {row}");
            all_whole(&lines, &["Fail fast"], marker);
            borders_hold(&lines);
        }
    }
}

/// Inside the card (its notched fill, ▗▄▖ to ▝▀▘) nothing runs past its right edge, the column of its ▖.
fn borders_hold(lines: &[String]) {
    let top = lines.iter().position(|l| l.contains('▖')).expect("a card");
    let right = lines[top].chars().position(|c| c == '▖').unwrap();
    let bottom = top + lines[top..].iter().position(|l| l.contains('▘')).expect("its bottom edge");
    for l in &lines[top + 1..bottom] {
        let past: String = l.chars().skip(right).collect();
        assert!(past.trim().is_empty(), "a line runs past the card's edge:\n{}", lines.join("\n"));
    }
}

#[test]
fn tell_me_more_stays_inside_the_card() {
    for name in ["options", "questions"] {
        let lines = pane(66, &[name]);
        borders_hold(&lines);
        assert!(lines.iter().any(|l| l.contains("Tell me more")), "{name}");
    }
}

#[test]
fn the_key_bar_shortens_instead_of_overlapping() {
    let lines = pane(66, &["options"]);
    let bar = lines.last().unwrap();
    assert!(bar.contains("▐Enter▌ send answer") && bar.trim_end().ends_with("▐q▌ close"), "{bar}");
    // narrower still: keys drop from the end, whole, never cut
    let bar = pane(44, &["options"]).last().unwrap().clone();
    assert!(bar.trim_end().ends_with("▐q▌ close"), "{bar}");
    for cut in ["answe▐", "ope▐", "pic▐"] {
        assert!(!bar.contains(cut), "{bar}");
    }
}

#[test]
fn a_step_keeps_its_text_on_one_line_above_its_segments() {
    let lines = pane(66, &["steps"]);
    let text = lines.iter().position(|l| l.contains("1. Put ▐PAYCO_SANDBOX_KEY▌ in ▐.env.local▌")).expect("one line");
    let seg = lines.iter().position(|l| l.contains("✓ Done")).unwrap();
    assert!(seg > text, "{}", lines.join("\n"));
    borders_hold(&lines);
}

#[test]
fn chips_wrap_as_a_row() {
    let lines = pane(52, &["goahead"]);
    let rows: Vec<usize> = lines.iter().enumerate().filter(|(_, l)| l.contains("⌸ ")).map(|(i, _)| i).collect();
    assert_eq!(rows.len(), 2, "three chips on two lines:\n{}", lines.join("\n"));
    assert_eq!(rows[1], rows[0] + 1, "no blank row between chip lines:\n{}", lines.join("\n"));
    assert!(lines[rows[0]].contains("CartStore.ts") && lines[rows[0]].contains("auth.ts"));
}

#[test]
fn the_drop_hint_wraps_inside_its_dashed_outline() {
    let lines = pane(66, &["claim"]);
    let dashed: Vec<&String> = lines.iter().filter(|l| l.matches('┆').count() > 0).collect();
    assert!(dashed.len() >= 3, "the hint takes a second line:\n{}", lines.join("\n"));
    for l in &dashed {
        assert_eq!(l.matches('┆').count(), 2, "the hint runs past the border: {l}");
    }
    assert!(lines.iter().any(|l| l.contains("answer") && l.contains('┆')));
    borders_hold(&lines);
}
