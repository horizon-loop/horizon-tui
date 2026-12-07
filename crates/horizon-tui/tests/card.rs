//! A card is a raised fill with notched corners, as HorizonUI's card sits on its canvas.

use horizon_tui::Screen;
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
