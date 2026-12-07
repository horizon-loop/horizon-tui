//! A card is a raised fill with notched corners, as HorizonUI's card sits on its canvas; in the rich mode, pixels.

use horizon_tui::Screen;
use horizon_tui::chrome;
use horizon_tui::color::{Color, Depth, Rgb, Scheme};
use horizon_tui::theme::Tok;
use horizon_tui::widgets::card_frame;

fn fill_on(scheme: Scheme, base: Rgb) -> Option<Color> {
    let mut s = Screen::new(20, 6, scheme, Depth::TrueColor, base);
    card_frame(&mut s, 0, 0, 20, 2, None);
    s.cell(5, 1).unwrap().bg
}

#[test]
fn the_fill_stands_off_the_terminal() {
    let rgb = |t: Tok, sc: Scheme| Some(Color::Rgb(t.value(sc).rgb));
    // dark: the surface on the canvas
    assert_eq!(fill_on(Scheme::Dark, Tok::Canvas.value(Scheme::Dark).rgb), rgb(Tok::Surface, Scheme::Dark));
    // light on a white terminal: the canvas grey
    assert_eq!(fill_on(Scheme::Light, Rgb(255, 255, 255)), rgb(Tok::Canvas, Scheme::Light));
    // light on a terminal that is that grey already: the web's white card
    assert_eq!(fill_on(Scheme::Light, Tok::Canvas.value(Scheme::Light).rgb), rgb(Tok::Surface, Scheme::Light));
}

#[test]
fn sixteen_colours_keep_the_outline() {
    let mut s = Screen::new(20, 6, Scheme::Dark, Depth::Ansi16, Tok::Canvas.value(Scheme::Dark).rgb);
    card_frame(&mut s, 0, 0, 20, 2, None);
    assert!(s.plain().lines().next().unwrap().starts_with('╭'));
}

#[test]
fn rich_mode_draws_the_card_as_board_f1s_rich_column() {
    // board f1's rich card at a 62-column, 20-row card (cells 7.8 x 17 there): the rect from the middle of its first
    // row to the middle of its last, its line inside the edge, 14 px corners; dark: surface with line-soft (#1c1d1f,
    // #2a2b2e), light: the web's white card with its line (#ffffff, #e7e8ea)
    for (scheme, fill, line) in [(Scheme::Dark, "#1c1d1f", "#2a2b2e"), (Scheme::Light, "#ffffff", "#e7e8ea")] {
        let mut s = Screen::with_default_base(62, 20, scheme, Depth::TrueColor);
        s.rich = true;
        card_frame(&mut s, 0, 0, 62, 18, None);
        assert_eq!(s.cell(0, 0).unwrap().ch, ' ', "no notch glyphs: the picture draws the corners");
        assert!(s.cell(5, 3).unwrap().pix, "the cells keep the default background over the picture");
        let svg = chrome::svg(&s.chrome, 62, 20, (8, 17));
        let rect = format!(
            r#"<rect x="0.50" y="9.00" width="495.00" height="322.00" rx="14.00" fill="{fill}" stroke="{line}" stroke-width="1.00"/>"#
        );
        assert!(svg.contains(&rect), "{scheme:?}: {svg}");
    }
}
