//! A narrow pane (66 columns, as bluedoc's feed design draws it): nothing runs past a border, the key bar never
//! overlaps, a step's text keeps its line, and chips wrap as a row.

use horizon_a2ui_tui::app::{App, Look, Opts};
use horizon_tui::color::{Depth, Scheme};
use horizon_tui::theme::Tok;

/// The pane's text at `w` columns, half-block caps so every glyph reads plainly.
fn pane(w: i32, names: &[&str]) -> Vec<String> {
    let look =
        Look { scheme: Scheme::Dark, depth: Depth::TrueColor, base: Tok::Canvas.value(Scheme::Dark).rgb, round: false };
    let mut a = App::new(w, 44, look, Opts { data_changes: true, ..Opts::default() });
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/feed");
    for n in names {
        for l in std::fs::read_to_string(dir.join(format!("{n}.jsonl"))).unwrap().lines() {
            a.line(l);
        }
    }
    a.frame();
    a.frame().plain().lines().map(str::to_owned).collect()
}

/// Inside a card every line ends on the card's right border, at the same column as its top-right corner.
fn borders_hold(lines: &[String]) {
    let col = |l: &str, c: char| l.chars().position(|x| x == c);
    let right = lines.iter().find_map(|l| col(l, '╮')).expect("a card");
    for l in lines.iter().filter(|l| l.starts_with(" │")) {
        assert_eq!(l.chars().nth(right), Some('│'), "a line runs past the card's border:\n{}", lines.join("\n"));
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
    assert!(bar.contains("▐Enter▌ answer") && bar.trim_end().ends_with("▐q▌ close"), "{bar}");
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
