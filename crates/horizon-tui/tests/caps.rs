use horizon_tui::caps::{Caps, Env, Graphics, GraphicsChoice, Options, Source};
use horizon_tui::{Depth, Rgb, Scheme, Tok};

/// Environment variables as `(name, value)` pairs.
type Vars<'a> = &'a [(&'a str, &'a str)];

fn env(vars: Vars) -> Env {
    let mut e = Env::default();
    for &(k, v) in vars {
        let v = Some(v.to_string());
        match k {
            "TERM" => e.term = v,
            "TERM_PROGRAM" => e.term_program = v,
            "COLORTERM" => e.colorterm = v,
            "COLORFGBG" => e.colorfgbg = v,
            "NO_COLOR" => e.no_color = true,
            "KITTY_WINDOW_ID" => e.kitty_window_id = true,
            "HERDR_PANE_ID" | "HC_TERMINAL_ID" => e.herdr = true,
            "TMUX" => e.tmux = true,
            "LANG" => e.locale = v,
            _ => panic!("unknown variable {k}"),
        }
    }
    e
}

fn decide(vars: Vars) -> Caps {
    Caps::decide(&env(vars), &Options::default(), None)
}

const DARK_BG: Rgb = Rgb(0x1e, 0x1e, 0x2e);
const LIGHT_BG: Rgb = Rgb(0xfa, 0xfa, 0xf8);

#[test]
fn depth_follows_the_environment() {
    let cases: &[(Vars, Depth)] = &[
        (&[], Depth::Ansi16),
        (&[("TERM", "xterm")], Depth::Ansi16),
        (&[("TERM", "xterm-256color")], Depth::Ansi256),
        (&[("TERM", "screen-256color")], Depth::Ansi256),
        (&[("TERM", "xterm-256color"), ("TERM_PROGRAM", "Apple_Terminal")], Depth::Ansi256),
        (&[("TERM", "xterm"), ("COLORTERM", "truecolor")], Depth::TrueColor),
        (&[("TERM", "xterm"), ("COLORTERM", "24bit")], Depth::TrueColor),
        (&[("TERM", "xterm-256color"), ("TERM_PROGRAM", "iTerm.app")], Depth::TrueColor),
        (&[("TERM", "xterm-256color"), ("TERM_PROGRAM", "WezTerm")], Depth::TrueColor),
        (&[("TERM", "xterm-256color"), ("TERM_PROGRAM", "ghostty")], Depth::TrueColor),
        (&[("TERM", "xterm-256color"), ("TERM_PROGRAM", "vscode")], Depth::TrueColor),
        (&[("TERM", "xterm-kitty")], Depth::TrueColor),
        (&[("TERM", "xterm-ghostty")], Depth::TrueColor),
        (&[("TERM", "wezterm")], Depth::TrueColor),
        (&[("TERM", "xterm-256color"), ("COLORTERM", "truecolor"), ("NO_COLOR", "1")], Depth::Ansi16),
        (&[("TERM", "dumb"), ("COLORTERM", "truecolor")], Depth::Ansi16),
    ];
    for (vars, want) in cases {
        assert_eq!(decide(vars).depth, *want, "{vars:?}");
    }
}

#[test]
fn color_flag_wins_over_the_environment() {
    let e = env(&[("TERM", "dumb"), ("NO_COLOR", "1")]);
    let opts = Options { color: Some(Depth::TrueColor), ..Options::default() };
    assert_eq!(Caps::decide(&e, &opts, None).depth, Depth::TrueColor);
    let e = env(&[("COLORTERM", "truecolor")]);
    let opts = Options { color: Some(Depth::Ansi256), ..Options::default() };
    assert_eq!(Caps::decide(&e, &opts, None).depth, Depth::Ansi256);
}

#[test]
fn scheme_from_osc11_then_colorfgbg_then_dark() {
    let cases: &[(Vars, Option<Rgb>, Scheme, Source)] = &[
        (&[], None, Scheme::Dark, Source::Default),
        (&[], Some(DARK_BG), Scheme::Dark, Source::Osc11),
        (&[], Some(LIGHT_BG), Scheme::Light, Source::Osc11),
        (&[("COLORFGBG", "15;0")], Some(LIGHT_BG), Scheme::Light, Source::Osc11),
        (&[("COLORFGBG", "0;15")], Some(DARK_BG), Scheme::Dark, Source::Osc11),
        (&[("COLORFGBG", "0;15")], None, Scheme::Light, Source::Colorfgbg),
        (&[("COLORFGBG", "0;7")], None, Scheme::Light, Source::Colorfgbg),
        (&[("COLORFGBG", "15;0")], None, Scheme::Dark, Source::Colorfgbg),
        (&[("COLORFGBG", "7;8")], None, Scheme::Dark, Source::Colorfgbg),
        (&[("COLORFGBG", "0;default;15")], None, Scheme::Light, Source::Colorfgbg),
        (&[("COLORFGBG", "15;default;0")], None, Scheme::Dark, Source::Colorfgbg),
        (&[("COLORFGBG", "15;default")], None, Scheme::Dark, Source::Default),
        (&[("COLORFGBG", "0;12")], None, Scheme::Dark, Source::Default),
    ];
    for (vars, osc11, scheme, source) in cases {
        let c = Caps::decide(&env(vars), &Options::default(), *osc11);
        assert_eq!((c.scheme, c.background_source), (*scheme, *source), "{vars:?} {osc11:?}");
        assert_eq!(c.background_reported, *osc11);
    }
}

#[test]
fn theme_flag_wins_over_osc11_and_colorfgbg() {
    let e = env(&[("COLORFGBG", "0;15")]);
    let opts = Options { theme: Some(Scheme::Dark), ..Options::default() };
    let c = Caps::decide(&e, &opts, Some(LIGHT_BG));
    assert_eq!(c.scheme, Scheme::Dark);
    // A light report under a dark theme is not the pane's base.
    assert_eq!(c.background, Tok::Canvas.value(Scheme::Dark).rgb);
    assert_eq!(c.background_source, Source::Flag);
    assert_eq!(c.background_reported, Some(LIGHT_BG));

    let opts = Options { theme: Some(Scheme::Light), ..Options::default() };
    let c = Caps::decide(&e, &opts, Some(LIGHT_BG));
    assert_eq!((c.scheme, c.background, c.background_source), (Scheme::Light, LIGHT_BG, Source::Osc11));
}

#[test]
fn background_is_the_report_or_the_scheme_default() {
    let c = Caps::decide(&Env::default(), &Options::default(), Some(DARK_BG));
    assert_eq!(c.background, DARK_BG);
    let c = Caps::decide(&Env::default(), &Options::default(), None);
    assert_eq!(c.background, Tok::Canvas.value(Scheme::Dark).rgb);
    let c = decide(&[("COLORFGBG", "0;15")]);
    assert_eq!(c.background, Tok::Surface.value(Scheme::Light).rgb);
}

#[test]
fn round_caps_where_the_terminal_draws_them() {
    let cases: &[(Vars, bool, Source)] = &[
        (&[("TERM", "xterm-kitty")], true, Source::Env),
        (&[("TERM", "xterm-256color"), ("KITTY_WINDOW_ID", "1")], true, Source::Env),
        (&[("TERM", "xterm-ghostty")], true, Source::Env),
        (&[("TERM", "xterm-256color"), ("TERM_PROGRAM", "ghostty")], true, Source::Env),
        (&[("TERM", "xterm-256color"), ("TERM_PROGRAM", "WezTerm")], true, Source::Env),
        (&[("TERM", "wezterm")], true, Source::Env),
        (&[("TERM", "xterm-256color"), ("TERM_PROGRAM", "Apple_Terminal")], false, Source::Default),
        (&[("TERM", "xterm-256color"), ("TERM_PROGRAM", "iTerm.app")], false, Source::Default),
        // Rex sets TERM_PROGRAM=rex and draws with Ghostty's renderer
        (&[("TERM", "xterm-256color"), ("TERM_PROGRAM", "rex"), ("COLORTERM", "truecolor")], true, Source::Env),
        // a Herdr pane: round whatever the inherited TERM_PROGRAM says (Herdr draws them itself)
        (&[("TERM", "xterm-256color"), ("TERM_PROGRAM", "ghostty"), ("HERDR_PANE_ID", "w1:p2")], true, Source::Env),
        (
            &[("TERM", "xterm-256color"), ("TERM_PROGRAM", "Apple_Terminal"), ("HERDR_PANE_ID", "w1:p2")],
            true,
            Source::Env,
        ),
        (&[("TERM", "xterm-256color"), ("HERDR_PANE_ID", "w1:p2")], true, Source::Env),
        // a Herdr.app pane: a herdr-core terminal, TERM_PROGRAM=ghostty inherited, HC_TERMINAL_ID set
        (&[("TERM", "xterm-256color"), ("TERM_PROGRAM", "ghostty"), ("HC_TERMINAL_ID", "t12")], true, Source::Env),
        (
            &[("TERM", "xterm-256color"), ("TERM_PROGRAM", "Apple_Terminal"), ("HC_TERMINAL_ID", "t12")],
            true,
            Source::Env,
        ),
        (&[("TERM", "xterm-256color"), ("TERM_PROGRAM", "Herdr")], false, Source::Default),
        (&[("TERM", "xterm-256color"), ("TERM_PROGRAM", "tmux")], false, Source::Default),
        (&[], false, Source::Default),
    ];
    for (vars, round, source) in cases {
        let c = decide(vars);
        assert_eq!((c.round_caps, c.round_source), (*round, *source), "{vars:?}");
    }
}

#[test]
fn nerd_icons_where_the_terminal_ships_the_font() {
    let cases: &[(Vars, bool)] = &[
        (&[("TERM", "xterm-ghostty")], true),
        (&[("TERM", "xterm-kitty")], true),
        (&[("TERM", "xterm-256color"), ("TERM_PROGRAM", "rex")], true),
        (&[("TERM", "xterm-256color"), ("TERM_PROGRAM", "ghostty"), ("HC_TERMINAL_ID", "t12")], true),
        (&[("TERM", "xterm-256color"), ("TERM_PROGRAM", "Apple_Terminal"), ("HERDR_PANE_ID", "w1:p2")], true),
        (&[("TERM", "xterm-256color"), ("TERM_PROGRAM", "Apple_Terminal")], false),
        (&[("TERM", "xterm-256color"), ("TERM_PROGRAM", "iTerm.app")], false),
        (&[], false),
    ];
    for (vars, nerd) in cases {
        let c = decide(vars);
        let source = if *nerd { Source::Env } else { Source::Default };
        assert_eq!((c.nerd_icons, c.icons_source), (*nerd, source), "{vars:?}");
    }
    let ghostty = env(&[("TERM", "xterm-ghostty")]);
    let c = Caps::decide(&ghostty, &Options { nerd_icons: Some(false), ..Options::default() }, None);
    assert_eq!((c.nerd_icons, c.icons_source), (false, Source::Flag), "--icons unicode");
    let apple = env(&[("TERM_PROGRAM", "Apple_Terminal")]);
    let c = Caps::decide(&apple, &Options { nerd_icons: Some(true), ..Options::default() }, None);
    assert_eq!((c.nerd_icons, c.icons_source), (true, Source::Flag), "--icons nerd");
    let c = Caps::decide(&ghostty, &Options { ascii: true, ..Options::default() }, None);
    assert!(!c.nerd_icons, "--ascii draws no Nerd Font icons");
}

#[test]
fn rich_mode_where_kitty_answers_with_a_cell_size() {
    let auto = Options::default();
    let tc = Depth::TrueColor;
    // the environment decides first, without asking
    let ask = |vars: Vars| GraphicsChoice::without_asking(&env(vars), &auto, tc);
    assert_eq!(ask(&[("TERM", "xterm-ghostty")]), None, "Ghostty: ask");
    assert_eq!(ask(&[("TERM_PROGRAM", "rex")]), None, "Rex: ask");
    // Herdr is asked: a Herdr.app pane answers kitty, a background herdr-core terminal doesn't
    assert_eq!(ask(&[("TERM_PROGRAM", "ghostty"), ("HC_TERMINAL_ID", "t12")]), None, "Herdr.app: ask");
    assert_eq!(ask(&[("HERDR_PANE_ID", "w1:p2")]), None, "the herdr multiplexer: ask");
    let c = ask(&[("TMUX", "/tmp/tmux-501/default")]).expect("decided without asking");
    assert_eq!((c.graphics, c.source), (Graphics::Cells, Source::Env), "tmux");
    // Herdr.app's 9x20 px cells
    let c = GraphicsChoice::from_answers(&auto, true, Some((9, 20)));
    assert_eq!(c.graphics, Graphics::Kitty { cell_px: (9, 20) });
    let c = GraphicsChoice::without_asking(&env(&[]), &auto, Depth::Ansi16).unwrap();
    assert_eq!(c.graphics, Graphics::Cells, "16 colours keep the outlines");
    // then the answers
    let c = GraphicsChoice::from_answers(&auto, true, Some((8, 17)));
    assert_eq!((c.graphics, c.source), (Graphics::Kitty { cell_px: (8, 17) }, Source::Env));
    assert_eq!(GraphicsChoice::from_answers(&auto, true, None).graphics, Graphics::Cells, "no cell size, no pixels");
    assert_eq!(GraphicsChoice::from_answers(&auto, false, Some((8, 16))).graphics, Graphics::Cells);
    // the flag
    let off = Options { graphics: Some(false), ..Options::default() };
    let c = GraphicsChoice::without_asking(&env(&[("TERM", "xterm-ghostty")]), &off, tc).unwrap();
    assert_eq!((c.graphics, c.source), (Graphics::Cells, Source::Flag));
    let kitty = Options { graphics: Some(true), ..Options::default() };
    assert_eq!(
        GraphicsChoice::without_asking(&env(&[("HC_TERMINAL_ID", "t12")]), &kitty, tc),
        None,
        "--graphics kitty asks"
    );
    let c = GraphicsChoice::from_answers(&kitty, false, None);
    assert_eq!((c.graphics, c.source), (Graphics::Kitty { cell_px: (8, 16) }, Source::Flag));
    let v: serde_json::Value = serde_json::from_str(&format!(
        "{{{}}}",
        GraphicsChoice::from_answers(&auto, true, Some((10, 20))).to_json_fields()
    ))
    .unwrap();
    assert_eq!(
        v,
        serde_json::json!({"rich": "kitty", "richCellPx": [10, 20], "richSource": "env", "richWhy": "kitty answered"})
    );
}

#[test]
fn caps_flag_wins() {
    let kitty = env(&[("TERM", "xterm-kitty")]);
    let opts = Options { round_caps: Some(false), ..Options::default() };
    let c = Caps::decide(&kitty, &opts, None);
    assert_eq!((c.round_caps, c.round_source), (false, Source::Flag));
    let apple = env(&[("TERM_PROGRAM", "Apple_Terminal")]);
    let opts = Options { round_caps: Some(true), ..Options::default() };
    let c = Caps::decide(&apple, &opts, None);
    assert_eq!((c.round_caps, c.round_source), (true, Source::Flag));
    let herdr = env(&[("TERM", "xterm-256color"), ("HERDR_PANE_ID", "w1:p2")]);
    let opts = Options { round_caps: Some(false), ..Options::default() };
    let c = Caps::decide(&herdr, &opts, None);
    assert_eq!((c.round_caps, c.round_source), (false, Source::Flag), "--caps half beats Herdr's rule");
}

#[test]
fn apple_terminal_is_256_colours_with_half_caps() {
    let c = decide(&[("TERM", "xterm-256color"), ("TERM_PROGRAM", "Apple_Terminal"), ("LANG", "en_US.UTF-8")]);
    assert_eq!(c.depth, Depth::Ansi256);
    assert!(!c.round_caps);
    assert!(c.utf8);
}

#[test]
fn mouse_defaults_on() {
    assert!(decide(&[]).mouse);
    let opts = Options { mouse: Some(false), ..Options::default() };
    assert!(!Caps::decide(&Env::default(), &opts, None).mouse);
}

#[test]
fn utf8_from_the_locale_unless_ascii() {
    let cases: &[(Option<&str>, bool)] = &[
        (Some("en_US.UTF-8"), true),
        (Some("C.utf8"), true),
        (Some("de_DE.Utf-8"), true),
        (Some("C"), false),
        (Some("en_US.ISO-8859-1"), false),
        (None, false),
    ];
    for (locale, want) in cases {
        let e = Env { locale: locale.map(String::from), ..Env::default() };
        assert_eq!(Caps::decide(&e, &Options::default(), None).utf8, *want, "{locale:?}");
    }
    let e = Env { locale: Some("en_US.UTF-8".into()), ..Env::default() };
    let opts = Options { ascii: true, ..Options::default() };
    let c = Caps::decide(&e, &opts, None);
    assert!(!c.utf8 && c.ascii);
}

#[test]
fn probe_json_reports_decisions_and_raw_env() {
    let e = env(&[("TERM", "xterm-kitty"), ("COLORTERM", "truecolor"), ("LANG", "en_US.UTF-8")]);
    let c = Caps::decide(&e, &Options::default(), Some(LIGHT_BG));
    let v: serde_json::Value = serde_json::from_str(&c.to_json(&e)).unwrap();
    assert_eq!(
        v,
        serde_json::json!({
            "depth": "truecolor",
            "scheme": "light",
            "background": "#fafaf8",
            "backgroundReported": "#fafaf8",
            "backgroundSource": "osc11",
            "roundCaps": true,
            "roundSource": "env",
            "icons": "nerd",
            "iconsSource": "env",
            "mouse": true,
            "utf8": true,
            "ascii": false,
            "herdr": false,
            "term": "xterm-kitty",
            "termProgram": null,
            "colorterm": "truecolor",
        })
    );

    let e = Env { term: Some("we\"ird\\".into()), ..Env::default() };
    let c = Caps::decide(&e, &Options::default(), None);
    let v: serde_json::Value = serde_json::from_str(&c.to_json(&e)).unwrap();
    assert_eq!(v["depth"], "16");
    assert_eq!(v["background"], Tok::Canvas.value(Scheme::Dark).rgb.hex());
    assert_eq!(v["backgroundReported"], serde_json::Value::Null);
    assert_eq!(v["backgroundSource"], "default");
    assert_eq!(v["term"], "we\"ird\\");
}
