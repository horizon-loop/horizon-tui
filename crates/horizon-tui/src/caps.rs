//! What the terminal can draw: colour depth, light or dark, the pane's background, round caps, mouse and UTF-8,
//! decided from the environment, command-line flags and the terminal's OSC 11 answer.

use std::time::Duration;

use crate::color::{Depth, Rgb, Scheme};
use crate::theme::Tok;

/// The environment variables capability detection reads. Empty values count as unset.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Env {
    pub term: Option<String>,
    pub term_program: Option<String>,
    pub colorterm: Option<String>,
    pub colorfgbg: Option<String>,
    /// `NO_COLOR` is set and not empty.
    pub no_color: bool,
    /// `KITTY_WINDOW_ID` is set.
    pub kitty_window_id: bool,
    /// Inside a Herdr pane: the herdr multiplexer's (`HERDR_PANE_ID` is set, or `HERDR_ENV=1`) or Herdr.app's, whose
    /// panes are herdr-core terminals (`HC_TERMINAL_ID` is set; they inherit `TERM_PROGRAM=ghostty`).
    pub herdr: bool,
    /// Inside tmux (`TMUX` is set): kitty graphics only pass through with its passthrough on, so cells.
    pub tmux: bool,
    /// The first set of `LC_ALL`, `LC_CTYPE`, `LANG`.
    pub locale: Option<String>,
}

impl Env {
    pub fn from_process() -> Env {
        let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        Env {
            term: var("TERM"),
            term_program: var("TERM_PROGRAM"),
            colorterm: var("COLORTERM"),
            colorfgbg: var("COLORFGBG"),
            no_color: var("NO_COLOR").is_some(),
            kitty_window_id: var("KITTY_WINDOW_ID").is_some(),
            herdr: var("HERDR_PANE_ID").is_some()
                || var("HERDR_ENV").as_deref() == Some("1")
                || var("HC_TERMINAL_ID").is_some(),
            tmux: var("TMUX").is_some(),
            locale: var("LC_ALL").or_else(|| var("LC_CTYPE")).or_else(|| var("LANG")),
        }
    }

    fn term_is(&self, names: &[&str]) -> bool {
        self.term.as_deref().is_some_and(|t| names.contains(&t))
    }

    fn term_program_is(&self, names: &[&str]) -> bool {
        self.term_program.as_deref().is_some_and(|t| names.contains(&t))
    }

    fn dumb(&self) -> bool {
        self.term.as_deref() == Some("dumb")
    }
}

/// Command-line choices; `None` leaves the decision to detection.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// `--color`
    pub color: Option<Depth>,
    /// `--theme`
    pub theme: Option<Scheme>,
    /// `--caps`: `true` round, `false` half blocks.
    pub round_caps: Option<bool>,
    /// `--icons`: `true` Nerd Font, `false` Unicode.
    pub nerd_icons: Option<bool>,
    /// `--mouse`
    pub mouse: Option<bool>,
    /// `--graphics`: `true` kitty, `false` off (cells).
    pub graphics: Option<bool>,
    /// `--ascii`: draw ASCII only.
    pub ascii: bool,
}

/// Where a decision came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    Flag,
    Osc11,
    Colorfgbg,
    Env,
    Default,
}

impl Source {
    fn name(self) -> &'static str {
        match self {
            Source::Flag => "flag",
            Source::Osc11 => "osc11",
            Source::Colorfgbg => "colorfgbg",
            Source::Env => "env",
            Source::Default => "default",
        }
    }
}

/// What a pane draws with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Caps {
    pub depth: Depth,
    pub scheme: Scheme,
    /// The pane's base: the reported background when it matches the scheme, else the scheme's default.
    pub background: Rgb,
    /// The terminal's OSC 11 answer, if it gave one.
    pub background_reported: Option<Rgb>,
    /// Where `background` (and, unless it is `Osc11` under a flag, `scheme`) came from.
    pub background_source: Source,
    pub round_caps: bool,
    pub round_source: Source,
    /// Icons: Material Design glyphs from Symbols Nerd Font, else Unicode.
    pub nerd_icons: bool,
    pub icons_source: Source,
    pub mouse: bool,
    pub utf8: bool,
    pub ascii: bool,
}

/// How a pane draws chrome: as cells, or as kitty pictures under the terminal's text (the rich mode).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Graphics {
    #[default]
    Cells,
    /// kitty graphics, with the cell size in pixels the chrome is drawn to.
    Kitty { cell_px: (u32, u32) },
}

/// The graphics decision and why it was made (for `--probe`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GraphicsChoice {
    pub graphics: Graphics,
    pub source: Source,
    pub why: &'static str,
}

impl GraphicsChoice {
    fn cells(source: Source, why: &'static str) -> GraphicsChoice {
        GraphicsChoice { graphics: Graphics::Cells, source, why }
    }

    /// Decided without asking the terminal: the flag, or an environment where pictures can't reach the screen or
    /// would clash with the cells (`None`: ask). Herdr.app's herdr-core terminals and Herdr's multiplexer draw no
    /// kitty graphics; tmux needs its passthrough; 16 colours and ASCII keep the outline fallback.
    pub fn without_asking(env: &Env, opts: &Options, depth: Depth) -> Option<GraphicsChoice> {
        match opts.graphics {
            Some(false) => Some(GraphicsChoice::cells(Source::Flag, "--graphics off")),
            Some(true) => None,
            None if env.herdr => Some(GraphicsChoice::cells(Source::Env, "a Herdr pane draws no kitty graphics")),
            None if env.tmux => Some(GraphicsChoice::cells(
                Source::Env,
                "tmux passes kitty graphics through only with its passthrough on",
            )),
            None if env.no_color || env.dumb() || opts.ascii || depth == Depth::Ansi16 => {
                Some(GraphicsChoice::cells(Source::Env, "16 colours or ASCII"))
            }
            None => None,
        }
    }

    /// From the terminal's answers: kitty's `OK` to its query and the cell size (CSI 16 t). The rich mode needs
    /// both; `--graphics kitty` takes kitty's word as given and 8x16 px cells when the size goes unreported.
    pub fn from_answers(opts: &Options, kitty: bool, cell_px: Option<(u32, u32)>) -> GraphicsChoice {
        if opts.graphics == Some(true) {
            let cell_px = cell_px.unwrap_or(DEFAULT_CELL_PX);
            return GraphicsChoice {
                graphics: Graphics::Kitty { cell_px },
                source: Source::Flag,
                why: "--graphics kitty",
            };
        }
        match (kitty, cell_px) {
            (true, Some(cell_px)) => {
                GraphicsChoice { graphics: Graphics::Kitty { cell_px }, source: Source::Env, why: "kitty answered" }
            }
            (true, None) => GraphicsChoice::cells(Source::Env, "kitty answered without a cell size"),
            (false, _) => GraphicsChoice::cells(Source::Default, "no kitty graphics"),
        }
    }

    /// The `--probe` fields: `rich`, `richCellPx`, `richSource`, `richWhy`.
    pub fn to_json_fields(&self) -> String {
        let (mode, px) = match self.graphics {
            Graphics::Cells => ("cells", "null".to_owned()),
            Graphics::Kitty { cell_px: (w, h) } => ("kitty", format!("[{w},{h}]")),
        };
        format!(
            "\"rich\":\"{mode}\",\"richCellPx\":{px},\"richSource\":\"{}\",\"richWhy\":{}",
            self.source.name(),
            json_str(self.why)
        )
    }
}

/// The cell size `--graphics kitty` assumes when the terminal doesn't report one.
const DEFAULT_CELL_PX: (u32, u32) = (8, 16);

/// Terminals that draw 24-bit colour without saying so in `COLORTERM`.
const TRUECOLOR_PROGRAMS: [&str; 4] = ["iTerm.app", "WezTerm", "ghostty", "vscode"];
/// Terminals that ship Symbols Nerd Font, so draw the round cap glyphs (U+E0B4-U+E0B7) and the Material Design
/// icons themselves. Rex renders with Ghostty's renderer and bundles the font.
const ROUND_PROGRAMS: [&str; 3] = ["WezTerm", "ghostty", "rex"];
const KNOWN_TERMS: [&str; 3] = ["xterm-kitty", "xterm-ghostty", "wezterm"];

/// How long `query_background` waits for the terminal's answer.
const QUERY_TIMEOUT: Duration = Duration::from_millis(150);

impl Caps {
    /// Decides from the environment, the flags and an OSC 11 answer (`None`: no answer). Pure.
    pub fn decide(env: &Env, opts: &Options, osc11: Option<Rgb>) -> Caps {
        let depth = opts.color.unwrap_or_else(|| depth_from_env(env));

        let (scheme, scheme_source) = match (opts.theme, osc11, colorfgbg_scheme(env)) {
            (Some(s), _, _) => (s, Source::Flag),
            (None, Some(bg), _) => (scheme_of(bg), Source::Osc11),
            (None, None, Some(s)) => (s, Source::Colorfgbg),
            (None, None, None) => (Scheme::Dark, Source::Default),
        };
        // A reported colour of the other scheme (a `--theme` against the terminal) would put the tokens on the
        // wrong side, so the pane takes the scheme's default then.
        let (background, background_source) = match osc11 {
            Some(bg) if scheme_of(bg) == scheme => (bg, Source::Osc11),
            _ => (default_background(scheme), scheme_source),
        };

        // A Herdr pane keeps the TERM_PROGRAM of wherever its session started, not of the client drawing it now.
        // Herdr's app draws Nerd Font glyphs itself (it bundles Symbols Nerd Font), so its panes count whatever the
        // inherited variables say; `--caps half` and `--icons unicode` cover attaching from a terminal without them.
        let ships_nerd =
            env.herdr || env.term_program_is(&ROUND_PROGRAMS) || env.term_is(&KNOWN_TERMS) || env.kitty_window_id;
        let by_terminal = |flag: Option<bool>| match flag {
            Some(v) => (v, Source::Flag),
            None if ships_nerd => (true, Source::Env),
            None => (false, Source::Default),
        };
        let (round_caps, round_source) = by_terminal(opts.round_caps);
        let (nerd_icons, icons_source) = by_terminal(opts.nerd_icons);

        let utf8 = !opts.ascii
            && env.locale.as_deref().is_some_and(|l| {
                let l = l.to_ascii_lowercase();
                l.contains("utf-8") || l.contains("utf8")
            });

        Caps {
            depth,
            scheme,
            background,
            background_reported: osc11,
            background_source,
            round_caps,
            round_source,
            nerd_icons: nerd_icons && !opts.ascii,
            icons_source,
            mouse: opts.mouse.unwrap_or(true),
            utf8,
            ascii: opts.ascii,
        }
    }

    /// Asks the terminal for its background (OSC 11) through `/dev/tty`, waiting at most 150 ms. `None` on any
    /// error, and without asking under `NO_COLOR` or `TERM=dumb`. Run it before the app reads terminal events.
    pub fn query_background() -> Option<Rgb> {
        let env = Env::from_process();
        if env.no_color || env.dumb() {
            return None;
        }
        let mut options = terminal_colorsaurus::QueryOptions::default();
        options.timeout = QUERY_TIMEOUT;
        let (r, g, b) = terminal_colorsaurus::background_color(options).ok()?.scale_to_8bit();
        Some(Rgb(r, g, b))
    }

    /// The `--probe` report: one JSON object of the decisions and the raw `TERM`, `TERM_PROGRAM`, `COLORTERM`.
    pub fn to_json(&self, env: &Env) -> String {
        let depth = match self.depth {
            Depth::TrueColor => "truecolor",
            Depth::Ansi256 => "256",
            Depth::Ansi16 => "16",
        };
        let scheme = match self.scheme {
            Scheme::Dark => "dark",
            Scheme::Light => "light",
        };
        let reported = self.background_reported.map(|c| json_str(&c.hex()));
        let opt = |v: &Option<String>| v.as_deref().map(json_str);
        format!(
            "{{\"depth\":\"{depth}\",\"scheme\":\"{scheme}\",\"background\":\"{}\",\"backgroundReported\":{},\
             \"backgroundSource\":\"{}\",\"roundCaps\":{},\"roundSource\":\"{}\",\"icons\":\"{}\",\
             \"iconsSource\":\"{}\",\"mouse\":{},\"utf8\":{},\
             \"ascii\":{},\"herdr\":{},\"term\":{},\"termProgram\":{},\"colorterm\":{}}}",
            self.background.hex(),
            reported.as_deref().unwrap_or("null"),
            self.background_source.name(),
            self.round_caps,
            self.round_source.name(),
            if self.nerd_icons { "nerd" } else { "unicode" },
            self.icons_source.name(),
            self.mouse,
            self.utf8,
            self.ascii,
            env.herdr,
            opt(&env.term).as_deref().unwrap_or("null"),
            opt(&env.term_program).as_deref().unwrap_or("null"),
            opt(&env.colorterm).as_deref().unwrap_or("null"),
        )
    }
}

fn depth_from_env(env: &Env) -> Depth {
    if env.no_color || env.dumb() {
        return Depth::Ansi16;
    }
    let colorterm = env.colorterm.as_deref().unwrap_or("");
    if colorterm.eq_ignore_ascii_case("truecolor") || colorterm.eq_ignore_ascii_case("24bit") {
        return Depth::TrueColor;
    }
    if env.term_program_is(&TRUECOLOR_PROGRAMS) || env.term_is(&KNOWN_TERMS) {
        return Depth::TrueColor;
    }
    if env.term.as_deref().is_some_and(|t| t.contains("256color")) {
        return Depth::Ansi256;
    }
    Depth::Ansi16
}

/// `COLORFGBG` is `fg;bg` or `fg;x;bg`; a background of 7 or 15 is light, 0-6 or 8 dark, anything else says nothing.
fn colorfgbg_scheme(env: &Env) -> Option<Scheme> {
    let bg = env.colorfgbg.as_deref()?.rsplit(';').next()?;
    match bg.trim().parse::<u8>().ok()? {
        7 | 15 => Some(Scheme::Light),
        0..=6 | 8 => Some(Scheme::Dark),
        _ => None,
    }
}

fn scheme_of(bg: Rgb) -> Scheme {
    if bg.luminance() > 0.5 { Scheme::Light } else { Scheme::Dark }
}

/// The background a scheme's panes assume when the terminal does not report one.
fn default_background(scheme: Scheme) -> Rgb {
    match scheme {
        Scheme::Dark => Tok::Canvas.value(scheme).rgb,
        Scheme::Light => Tok::Surface.value(scheme).rgb,
    }
}

fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
