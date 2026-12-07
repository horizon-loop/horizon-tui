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
