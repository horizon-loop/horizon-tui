//! A focused segment's ring closes on both sides: its arcs sit in the spaces either side of the segment, which the
//! next segment and the track's end used to paint over.

use horizon_tui::Screen;
use horizon_tui::color::{Depth, Scheme};
use horizon_tui::theme::Tok;
use horizon_tui::widgets::segmented;

const OPTIONS: [(&str, &str); 3] = [("Done", "✓"), ("Not yet", "◶"), ("Can't", "⊘")];

fn row(focused: usize, selected: Option<usize>) -> String {
    let mut s = Screen::new(40, 3, Scheme::Dark, Depth::TrueColor, Tok::Canvas.value(Scheme::Dark).rgb);
    segmented(&mut s, 1, 1, &OPTIONS, selected, Some(focused), None, false);
    s.plain().lines().nth(1).unwrap().to_owned()
}

#[test]
fn the_focus_ring_has_both_ends_on_every_segment() {
    for (focused, label) in [(0, "✓ Done"), (1, "◶ Not yet"), (2, "⊘ Can't")] {
        for selected in [None, Some(focused), Some((focused + 1) % 3)] {
            let line = row(focused, selected);
            let at = line.find(label).unwrap();
            let (before, after) = (&line[..at], &line[at + label.len()..]);
            // a picked segment is a pill: its own cap sits between the label and the ring
            let caps: &[char] = &[' ', '\u{e0b4}', '\u{e0b6}'];
            assert!(
                before.trim_end_matches(caps).ends_with('\u{e0b7}'),
                "left end of {label} ({selected:?}): {line:?}"
            );
            assert!(
                after.trim_start_matches(caps).starts_with('\u{e0b5}'),
                "right end of {label} ({selected:?}): {line:?}"
            );
        }
    }
}

/// HorizonUI's segments all have the same padding, picked or not: picking one moves no label and changes no width.
#[test]
fn picking_a_segment_moves_nothing() {
    let cols = |selected: Option<usize>| {
        let mut s = Screen::new(40, 3, Scheme::Dark, Depth::TrueColor, Tok::Canvas.value(Scheme::Dark).rgb);
        let w = segmented(&mut s, 1, 1, &OPTIONS, selected, None, None, false);
        let line = s.plain().lines().nth(1).unwrap().to_owned();
        let at = |l: &str| line[..line.find(l).unwrap()].chars().count();
        (w, at("Done"), at("Not yet"), at("Can't"))
    };
    let plain = cols(None);
    for i in 0..3 {
        assert_eq!(cols(Some(i)), plain, "picking segment {i}");
    }
    // and the picked one keeps a space between its caps and its label, as the others do
    for (i, label) in [(0, "✓ Done"), (1, "◶ Not yet"), (2, "⊘ Can't")] {
        let mut s = Screen::new(40, 3, Scheme::Dark, Depth::TrueColor, Tok::Canvas.value(Scheme::Dark).rgb);
        segmented(&mut s, 1, 1, &OPTIONS, Some(i), None, None, false);
        let line: Vec<char> = s.plain().lines().nth(1).unwrap().chars().collect();
        let text: String = line.iter().collect();
        let at = text[..text.find(label).unwrap()].chars().count();
        let end = at + label.chars().count();
        assert_eq!((line[at - 2], line[at - 1]), ('\u{e0b6}', ' '), "left of {label}: {text:?}");
        assert_eq!((line[end], line[end + 1]), (' ', '\u{e0b4}'), "right of {label}: {text:?}");
    }
}
