//! The rich mode draws the same components with their chrome as pixels: every word stays where the cells put it,
//! every region (what focus, asks and clicks land on) stays put, no chrome glyph is left in the cells, and the
//! chrome is there as shapes.

use horizon_tui::chrome::Shape;
use horizon_tui::color::{Depth, Scheme};
use horizon_tui::widgets::*;
use horizon_tui::{Screen, Tok};

/// Draws `draw` on a dark truecolor pane inside a card, in cells and in the rich mode.
fn both(draw: impl Fn(&mut Screen)) -> (Screen, Screen) {
    let make = |rich: bool| {
        let mut s = Screen::with_default_base(70, 30, Scheme::Dark, Depth::TrueColor);
        s.rich = rich;
        card_frame(&mut s, 0, 0, 70, 28, None);
        draw(&mut s);
        s
    };
    (make(false), make(true))
}

/// The cells' glyphs that are chrome: notches, half blocks, pill caps and ring arcs, rings' lines, dashed
/// outlines, radios.
fn chrome_glyph(c: char) -> bool {
    "▗▄▖▝▀▘▁▔╭╮╰╯┄┆◉○─".contains(c) || ('\u{e0b4}'..='\u{e0b7}').contains(&c)
}

/// Words as the reader sees them: every cell that is not chrome or an icon.
fn words(s: &Screen) -> Vec<(i32, i32, char)> {
    let mut out = Vec::new();
    for y in 0..s.h {
        for x in 0..s.w {
            let c = s.cell(x, y).unwrap().ch;
            let icon = ('\u{2190}'..='\u{2BFF}').contains(&c) || ('\u{F0000}'..='\u{FFFFF}').contains(&c);
            if c != ' ' && !chrome_glyph(c) && !icon {
                out.push((x, y, c));
            }
        }
    }
    out
}

fn check(name: &str, cells: &Screen, rich: &Screen) {
    assert_eq!(words(cells), words(rich), "{name}: the words move in the rich mode");
    let regions = |s: &Screen| s.regions.iter().map(|r| (r.name.clone(), r.x, r.y, r.w, r.h)).collect::<Vec<_>>();
    assert_eq!(regions(cells), regions(rich), "{name}: the regions move in the rich mode");
    let left: Vec<char> = (0..rich.h)
        .flat_map(|y| (0..rich.w).map(move |x| (x, y)))
        .map(|(x, y)| rich.cell(x, y).unwrap().ch)
        .filter(|c| chrome_glyph(*c))
        .collect();
    assert!(left.is_empty(), "{name}: chrome glyphs left in the rich cells: {left:?}\n{}", rich.plain());
    assert!(cells.chrome.is_empty(), "{name}: cells record no shapes");
}

fn icons(s: &Screen) -> Vec<&'static str> {
    s.chrome.iter().filter_map(|c| if let Shape::Icon { name, .. } = c { Some(*name) } else { None }).collect()
}

fn rects(s: &Screen) -> usize {
    s.chrome.iter().filter(|c| matches!(c, Shape::Rect { .. })).count()
}

#[test]
fn keys_badges_and_chips() {
    let (cells, rich) = both(|s| {
        let mut x = 3;
        x += key(s, x, 3, "Go", KeyVariant::Primary, KeyState::Focused, "▶", Some("go")) + 2;
        x += key(s, x, 3, "Not now", KeyVariant::Secondary, KeyState::Default, "", Some("not-now")) + 1;
        key(s, x, 3, "Change", KeyVariant::Ghost, KeyState::Default, "✎", Some("change"));
        badge(s, 3, 6, "Pushes", Tone::Warning, "⚠", Some("risk"));
        tag(s, 15, 6, "notes/app.py", "⌸", false, Some("file"), false, "");
    });
    check("keys", &cells, &rich);
    assert_eq!(icons(&rich), ["play", "pencil", "triangle-alert", "file-text"]);
    // Go's and Not now's stadiums, Go's ring, the badge's and the chip's stadiums (a ghost key has none)
    assert_eq!(rects(&rich), 1 + 5, "the card and five shapes: {:?}", rich.chrome);
}

#[test]
fn segments_and_fields() {
    let (cells, rich) = both(|s| {
        segmented(s, 3, 3, &[("Done", "✓"), ("Not yet", "◶"), ("Can't", "⊘")], Some(0), Some(1), Some("pick"), false);
        let f = FieldView { label: "Where you put it", placeholder: "~/notes/.env", ..Default::default() };
        field(s, 3, 6, 40, &f, Some("one"));
        let t = FieldView { value: "The first note saved.", rows: 2, ..Default::default() };
        field(s, 3, 9, 40, &t, Some("area"));
    });
    check("segments and fields", &cells, &rich);
    assert_eq!(icons(&rich), ["check", "clock", "ban"]);
    // the track, the picked segment, the ring; the field's stadium; the text area's block
    assert_eq!(rects(&rich), 1 + 5);
}

#[test]
fn code_alert_and_drop() {
    let (cells, rich) = both(|s| {
        let line = vec![("git push origin main".to_string(), CodeTok::Plain)];
        code_block(s, 3, 2, 60, "Command", "bash", &[line], KeyState::Default);
        inline_alert(s, 3, 8, 60, Tone::Warning, "warning", "Short supporting message.", "⚠");
        file_drop(s, 3, 13, 60, "Attach a screenshot", "Drop or paste an image", false, None);
    });
    check("code, alert and drop", &cells, &rich);
    assert_eq!(icons(&rich), ["copy", "triangle-alert", "upload"]);
    let dashed = rich.chrome.iter().any(|c| matches!(c, Shape::Rect { dash: true, .. }));
    assert!(dashed, "the drop's outline is dashed");
    let faint = rich.chrome.iter().any(|c| matches!(c, Shape::Rect { line_alpha, .. } if *line_alpha < 1.0));
    assert!(faint, "the alert's line in its tone at low alpha");
}

#[test]
fn a_question_with_its_pick_open() {
    let opt = |id: &str, label: &str| QOption { id: id.into(), label: label.into(), ..Default::default() };
    let q = QuestionView {
        title: "Which storage should the notes app use?".into(),
        description: "Recommend SQLite.".into(),
        value: vec!["sqlite".into()],
        open: Some("sqlite".into()),
        focus: Some("json".into()),
        options: vec![
            QOption {
                recommended: true,
                description: "One file, real queries".into(),
                pros: vec!["Search and sort in SQL".into()],
                cons: vec!["A schema to migrate".into()],
                ..opt("sqlite", "SQLite")
            },
            opt("json", "JSON files"),
        ],
        ..Default::default()
    };
    let (cells, rich) = both(|s| {
        question(s, 3, 2, 62, &q);
    });
    // labels turn bold in the rich mode (HorizonUI's), so compare the letters, not their attributes
    check("question", &cells, &rich);
    assert_eq!(icons(&rich), ["star", "chevron-up", "check", "chevron-down", "message-square"]);
    let circles = rich.chrome.iter().filter(|c| matches!(c, Shape::Circle { .. })).count();
    assert_eq!(circles, 2 + 1 + 1 + 1, "the picked radio's disc and dot, JSON files', Other's, Tell me more's");
    let lines = rich.chrome.iter().filter(|c| matches!(c, Shape::Line { .. })).count();
    assert_eq!(lines, 2, "a hairline between each two rows");
    let group = rich.tok(Tok::Surface, None);
    let Some(horizon_tui::Color::Rgb(tint)) = rich.tok(Tok::AccentTint, group) else { panic!("a tint") };
    assert!(rich.chrome.iter().any(|c| matches!(c, Shape::Rect { fill: Some(f), .. } if *f == tint)), "the tint");
}

#[test]
fn rich_option_rows_are_as_tall_as_horizonuis() {
    let opt = |id: &str, label: &str| QOption { id: id.into(), label: label.into(), ..Default::default() };
    let q = |rich: bool| QuestionView {
        title: "Which retry policy?".into(),
        options: vec![opt("a", "Backoff"), opt("b", "Fixed"), opt("c", "Fail fast")],
        rich,
        ..Default::default()
    };
    // three options and Other: three partings, each two rows instead of one
    assert_eq!(q(true).height(60), q(false).height(60) + 3);
    let mut s = Screen::with_default_base(70, 40, Scheme::Dark, Depth::TrueColor);
    s.rich = true;
    question(&mut s, 3, 2, 60, &q(true));
    let row_of = |label: &str| s.plain().lines().position(|l| l.contains(label)).unwrap() as f32;
    let (a, b, c) = (row_of("Backoff"), row_of("Fixed"), row_of("Fail fast"));
    assert_eq!((b - a, c - b), (3.0, 3.0), "an option every three rows");
    // the hairline between two options sits on the boundary halfway between their texts' middles
    let lines: Vec<f32> =
        s.chrome.iter().filter_map(|sh| if let Shape::Line { y, .. } = sh { Some(*y + 0.5) } else { None }).collect();
    assert!(lines.contains(&(a + 2.0)) && lines.contains(&(b + 2.0)), "{lines:?}");
    assert!(lines.iter().all(|y| y.fract() == 0.0), "on row boundaries: {lines:?}");
}

#[test]
fn the_focused_option_and_others_field_fill_their_rows() {
    let opt = |id: &str, label: &str| QOption { id: id.into(), label: label.into(), ..Default::default() };
    let q = QuestionView {
        title: "Which retry policy?".into(),
        options: vec![opt("a", "Backoff"), opt("b", "Fixed")],
        focus: Some("b".into()),
        rich: true,
        ..Default::default()
    };
    let mut s = Screen::with_default_base(70, 40, Scheme::Dark, Depth::TrueColor);
    s.rich = true;
    question(&mut s, 3, 2, 60, &q);
    let row_of = |label: &str| s.plain().lines().position(|l| l.contains(label)).unwrap() as f32;
    let (fixed, other) = (row_of("Fixed"), row_of("Other"));
    let rects: Vec<(f32, f32, f32)> = s
        .chrome
        .iter()
        .filter_map(|c| if let Shape::Rect { y, h, line_w, .. } = c { Some((*y, *h, *line_w)) } else { None })
        .collect();
    // the ring around Fixed: from the hairline above it to the one below (three rows), less its inset
    let ring = rects.iter().find(|r| r.2 == 2.0).expect("a focus ring");
    assert!((ring.0 - (fixed - 1.0 + 0.12)).abs() < 1e-4 && (ring.1 - 2.76).abs() < 1e-4, "{ring:?}");
    // Other's field: two rows tall, centred on its row
    assert!(rects.iter().any(|r| (r.0 - (other - 0.5)).abs() < 1e-4 && r.1 == 2.0), "{rects:?}");
}
