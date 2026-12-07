//! horizon-a2ui-tui: an A2UI 1.0 renderer for a terminal pane, drawn with HorizonUI.
//!
//! The host writes A2UI messages (and control lines) to its stdin, one JSON object per line; the pane draws on
//! /dev/tty and takes keys and the pointer from there; what the user does goes to stdout as JSON lines.

use std::io::{BufRead, IsTerminal, Write};
use std::sync::mpsc;

use crossterm::event::Event;
use horizon_a2ui_tui::{app, io};
use horizon_tui::caps::{Caps, Env, Graphics, GraphicsChoice, Options};
use horizon_tui::color::{Depth, Scheme};

const USAGE: &str = "\
horizon-a2ui-tui: an A2UI 1.0 renderer for a terminal pane, drawn with HorizonUI.

Usage: <host> | horizon-a2ui-tui [options]

  stdin    A2UI 1.0 messages, one per line (createSurface, updateComponents, updateDataModel,
           deleteSurface, ...), and host control lines (focus, notify, status, fold, readOnly,
           pin, place, copy, askState, marks).
  stdout   what the user does, one JSON line each: action, error, callAgentFunction, ...
  /dev/tty the pane: drawing, keys and the pointer.

Options:
  --color auto|truecolor|256|16   colour depth (default: detected)
  --theme auto|dark|light         scheme (default: the terminal's background, asked with OSC 11)
  --caps auto|round|half          pill ends: Powerline round caps or half blocks (default: by terminal;
                                  round in kitty, WezTerm, Ghostty, Rex and Herdr panes)
  --icons auto|nerd|unicode       icons: Material Design from Symbols Nerd Font, or Unicode (default: by
                                  terminal; Nerd Font in the same terminals as round caps)
  --mouse on|off                  pointer input (default: on)
  --ascii                         no Unicode beyond ASCII where it can be avoided
  --data-changes                  also write dataModelChanged per edit and close on quit (bluedoc)
  --asks                          point and ask: ? on an element, A for ask mode; writes ask lines
  --bell                          a notify line also rings the terminal bell (off by default)
  --graphics auto|kitty|off       chrome as kitty pictures under the text (the rich mode) or as cells (default:
                                  kitty where the terminal answers kitty's query and reports its cell size)
  --probe                         print what the terminal supports as JSON and exit
  --probe-mouse                   measure which pointer modifiers and pointer shapes reach the app here:
                                  follow the steps on screen, then a JSON summary goes to stdout
  --probe-graphics                draw a test picture with kitty graphics (placed, as Unicode placeholders,
                                  under text), iTerm2 inline images and sixel in turn, ask whether each
                                  shows, and print a JSON summary
  -h, --help                      this help
  -V, --version                   the version
";

struct Flags {
    opts: Options,
    probe: bool,
    probe_mouse: bool,
    probe_graphics: bool,
    data_changes: bool,
    asks: bool,
    bell: bool,
}

fn flags() -> Result<Flags, String> {
    let mut f = Flags {
        opts: Options::default(),
        probe: false,
        probe_mouse: false,
        probe_graphics: false,
        data_changes: false,
        asks: false,
        bell: false,
    };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let (name, inline) = match a.split_once('=') {
            Some((n, v)) => (n.to_owned(), Some(v.to_owned())),
            None => (a.clone(), None),
        };
        let mut value = || inline.clone().or_else(|| args.next()).ok_or(format!("{name} needs a value"));
        match name.as_str() {
            "--color" => {
                f.opts.color = match value()?.as_str() {
                    "auto" => None,
                    "truecolor" | "24bit" => Some(Depth::TrueColor),
                    "256" => Some(Depth::Ansi256),
                    "16" => Some(Depth::Ansi16),
                    v => return Err(format!("--color: unknown value {v:?}")),
                }
            }
            "--theme" => {
                f.opts.theme = match value()?.as_str() {
                    "auto" => None,
                    "dark" => Some(Scheme::Dark),
                    "light" => Some(Scheme::Light),
                    v => return Err(format!("--theme: unknown value {v:?}")),
                }
            }
            "--caps" => {
                f.opts.round_caps = match value()?.as_str() {
                    "auto" => None,
                    "round" => Some(true),
                    "half" => Some(false),
                    v => return Err(format!("--caps: unknown value {v:?}")),
                }
            }
            "--icons" => {
                f.opts.nerd_icons = match value()?.as_str() {
                    "auto" => None,
                    "nerd" => Some(true),
                    "unicode" => Some(false),
                    v => return Err(format!("--icons: unknown value {v:?}")),
                }
            }
            "--graphics" => {
                f.opts.graphics = match value()?.as_str() {
                    "auto" => None,
                    "kitty" => Some(true),
                    "off" => Some(false),
                    v => return Err(format!("--graphics: unknown value {v:?}")),
                }
            }
            "--mouse" => {
                f.opts.mouse = match value()?.as_str() {
                    "on" => Some(true),
                    "off" => Some(false),
                    v => return Err(format!("--mouse: unknown value {v:?}")),
                }
            }
            "--ascii" => f.opts.ascii = true,
            "--probe" => f.probe = true,
            "--probe-mouse" => f.probe_mouse = true,
            "--probe-graphics" => f.probe_graphics = true,
            "--data-changes" => f.data_changes = true,
            "--asks" => f.asks = true,
            "--bell" => f.bell = true,
            "-h" | "--help" => {
                print!("{USAGE}");
                std::process::exit(0);
            }
            "-V" | "--version" => {
                println!("horizon-a2ui-tui {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            other => return Err(format!("unknown option {other:?} (see --help)")),
        }
    }
    Ok(f)
}

enum Msg {
    Line(String),
    Eof,
    Ev(Event),
}

fn main() {
    let f = match flags() {
        Ok(f) => f,
        Err(e) => {
            eprintln!("horizon-a2ui-tui: {e}");
            std::process::exit(2);
        }
    };
    if f.probe_mouse || f.probe_graphics {
        let run = if f.probe_mouse { horizon_a2ui_tui::probe::mouse } else { horizon_a2ui_tui::graphics::interactive };
        match run() {
            Ok(json) => println!("{json}"),
            Err(e) => {
                eprintln!("horizon-a2ui-tui: {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    let env = Env::from_process();
    // OSC 11 goes out before anything reads the terminal's input
    let osc11 = if f.opts.theme.is_some() && f.opts.color.is_some() { None } else { Caps::query_background() };
    let caps = Caps::decide(&env, &f.opts, osc11);
    // pixel graphics: decided from the environment, else from one query (kitty, the cell size, DA1; 600 ms at most)
    let ask = || horizon_a2ui_tui::graphics::query(std::time::Duration::from_millis(600)).ok();
    let decided = GraphicsChoice::without_asking(&env, &f.opts, caps.depth);
    if f.probe {
        // the probe asks either way, to report what the pane answers for: kitty, iTerm2, sixel, the cell size
        let answers = ask();
        let rich = decided.unwrap_or_else(|| {
            let a = answers.clone().unwrap_or_default();
            GraphicsChoice::from_answers(&f.opts, a.kitty, a.cell_px)
        });
        let g = answers.map_or("null".into(), |a| a.to_json());
        let json = caps.to_json(&env);
        println!("{},\"graphics\":{g},{}}}", json.trim_end().trim_end_matches('}'), rich.to_json_fields());
        return;
    }
    let rich = decided.unwrap_or_else(|| {
        let a = ask().unwrap_or_default();
        GraphicsChoice::from_answers(&f.opts, a.kitty, a.cell_px)
    });
    let code = match run(&f, &caps, rich.graphics) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("horizon-a2ui-tui: {e}");
            1
        }
    };
    std::process::exit(code);
}

fn run(f: &Flags, caps: &Caps, graphics: Graphics) -> std::io::Result<()> {
    let mut tty = io::Tty::open(caps.mouse)?;
    let (w, h) = tty.size();
    let look = app::Look {
        scheme: caps.scheme,
        depth: caps.depth,
        base: caps.background,
        round: caps.round_caps && !caps.ascii,
        nerd: caps.nerd_icons,
    };
    let opts = app::Opts {
        data_changes: f.data_changes,
        asks: f.asks,
        stdout_is_tty: std::io::stdout().is_terminal(),
        bell: f.bell,
        graphics,
    };
    let mut app = app::App::new(w, h, look, opts);

    let (tx, rx) = mpsc::channel();
    let lines = tx.clone();
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        for l in stdin.lock().lines() {
            match l {
                Ok(l) => {
                    if lines.send(Msg::Line(l)).is_err() {
                        return;
                    }
                }
                Err(_) => break,
            }
        }
        let _ = lines.send(Msg::Eof);
    });
    std::thread::spawn(move || {
        while let Ok(ev) = crossterm::event::read() {
            if tx.send(Msg::Ev(ev)).is_err() {
                return;
            }
        }
    });

    let mut stdout = std::io::stdout();
    let mut eof = false;
    let screen = app.frame();
    tty.draw(&screen, caps.depth, caps.ascii)?;
    tty.pictures(&app.pictures)?;
    while let Ok(first) = rx.recv() {
        let mut next = Some(first);
        while let Some(m) = next {
            match m {
                Msg::Line(l) => app.line(&l),
                Msg::Eof => eof = true,
                Msg::Ev(Event::Key(k)) => app.key(k),
                Msg::Ev(Event::Mouse(m)) => app.mouse(m),
                Msg::Ev(Event::Paste(p)) => app.paste(&p),
                Msg::Ev(Event::Resize(w, h)) => {
                    tty.resized();
                    app.resize(w as i32, h as i32)
                }
                Msg::Ev(_) => {}
            }
            next = rx.try_recv().ok();
        }
        if !app.out.is_empty() {
            for l in app.out.drain(..) {
                if writeln!(stdout, "{l}").is_err() {
                    eof = true;
                    break;
                }
            }
            let _ = stdout.flush();
        }
        if !app.tty.is_empty() {
            let seqs = std::mem::take(&mut app.tty);
            tty.write_raw(&seqs)?;
        }
        if app.quit || eof {
            break;
        }
        let screen = app.frame();
        tty.draw(&screen, caps.depth, caps.ascii)?;
        tty.pictures(&app.pictures)?;
    }
    Ok(())
}
