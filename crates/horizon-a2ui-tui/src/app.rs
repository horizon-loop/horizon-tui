//! The pane: surfaces stacked in creation order, focus and keys, the pointer, point and ask, host control lines.
//! Headless: lines and key events go in, a [`Screen`] and output lines come out, so tests drive it without a
//! terminal.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use horizon_a2ui_core::eval::{Effect, Scope};
use horizon_a2ui_core::message::RendererMessage;
use horizon_a2ui_core::processor::MessageProcessor;
use horizon_a2ui_core::serde_json::{self, Map, Value, json};
use horizon_tui::caps::Graphics;
use horizon_tui::chrome::{self, Shape};
use horizon_tui::color::{Depth, Rgb, Scheme};
use horizon_tui::kitty::Picture;
use horizon_tui::markdown::Mark;
use horizon_tui::screen::{Attrs, Bg, Screen, width};
use horizon_tui::theme::Tok;
use horizon_tui::views::{self, AskKey, Askable, Cx, El, FocusId, Focusable, Kind, ViewState};
use horizon_tui::widgets::{self, AskState, KeyState, KeyVariant, Tone};

use crate::a2ui::{self, Instances, line, obj};
use crate::control::{self, Control};
use crate::files;

/// How the pane draws.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub scheme: Scheme,
    pub depth: Depth,
    pub base: Rgb,
    pub round: bool,
    /// Nerd Font icons (`Screen::nerd`).
    pub nerd: bool,
}

/// What the host turned on.
#[derive(Clone, Copy, Debug, Default)]
pub struct Opts {
    /// bluedoc's extras: `dataModelChanged` per edit, `close` on quit.
    pub data_changes: bool,
    /// Point and ask: `?`, ask mode, `ask` lines.
    pub asks: bool,
    /// Output lines go to the status line instead of stdout (stdout is the terminal).
    pub stdout_is_tty: bool,
    /// `--bell`: a `notify` line also rings the terminal bell.
    pub bell: bool,
    /// Chrome as cells or as kitty pictures under the text (`--graphics`).
    pub graphics: Graphics,
}

/// Key-bar entries: the key and what it does.
type KeyList = Vec<(&'static str, String)>;

/// A card's eyebrow: its kind, a badge (label, tone name), the time.
struct Meta {
    kind: String,
    badge: Option<(String, String)>,
    when: String,
}

struct AskOpen {
    target: Askable,
    text: String,
    caret: usize,
}

pub struct App {
    pub processor: MessageProcessor,
    order: Vec<String>,
    pinned: Vec<String>,
    folded: HashSet<String>,
    unfolded: HashSet<String>,
    read_only: HashSet<String>,
    fresh: HashSet<String>,
    /// The surface deleted last and where it stood: re-created next, it takes that place back (a host rebuilds a
    /// card whose components changed with deleteSurface and its full messages, as bluedoc's web feed does).
    tomb: Option<(String, usize, bool)>,
    locals: HashMap<(String, String, String), Value>,
    states: HashMap<FocusId, ViewState>,
    focus: Option<FocusId>,
    asks: HashMap<AskKey, AskState>,
    marks: HashMap<String, HashMap<String, Vec<Mark>>>,
    /// Each card's eyebrow, from `meta` control lines.
    metas: HashMap<String, Meta>,
    ask_mode: bool,
    ask: Option<AskOpen>,
    /// The element under the pointer while ⌥ (or ⌃) is held: it shows what a click would ask about.
    hover: Option<Askable>,
    /// The pointer is the help shape (OSC 22), as last written.
    pointer_help: bool,
    status: Option<String>,
    notice: Option<String>,
    scroll: i32,
    follow_focus: bool,
    new_cards: usize,
    pending_focus: Option<(String, Option<String>)>,
    /// Lines for stdout.
    pub out: Vec<String>,
    /// Escape sequences for the terminal (notifications, clipboard, the bell with `--bell`).
    pub tty: Vec<String>,
    /// The rich mode: the last frame's chrome pictures, one per card, for the kitty writer.
    pub pictures: Vec<Picture>,
    /// Each card's last PNG and its fingerprint, so an unchanged card is not drawn again.
    pngs: HashMap<String, (u64, Rc<Vec<u8>>)>,
    pub quit: bool,
    pub w: i32,
    pub h: i32,
    look: Look,
    opts: Opts,
    // the last frame
    focusables: Vec<Focusable>,
    askables: Vec<Askable>,
    instances: HashMap<String, Instances>,
    view_h: i32,
    content_h: i32,
}

impl App {
    pub fn new(w: i32, h: i32, look: Look, opts: Opts) -> App {
        App {
            processor: a2ui::processor(),
            order: Vec::new(),
            pinned: Vec::new(),
            folded: HashSet::new(),
            unfolded: HashSet::new(),
            read_only: HashSet::new(),
            fresh: HashSet::new(),
            tomb: None,
            locals: HashMap::new(),
            states: HashMap::new(),
            focus: None,
            asks: HashMap::new(),
            marks: HashMap::new(),
            metas: HashMap::new(),
            ask_mode: false,
            ask: None,
            hover: None,
            pointer_help: false,
            status: None,
            notice: None,
            scroll: 0,
            follow_focus: true,
            new_cards: 0,
            pending_focus: None,
            out: Vec::new(),
            tty: Vec::new(),
            pictures: Vec::new(),
            pngs: HashMap::new(),
            quit: false,
            w,
            h,
            look,
            opts,
            focusables: Vec::new(),
            askables: Vec::new(),
            instances: HashMap::new(),
            view_h: h,
            content_h: 0,
        }
    }

    pub fn resize(&mut self, w: i32, h: i32) {
        self.w = w;
        self.h = h;
        self.follow_focus = true;
    }

    // ---------- input from the host ----------

    /// One line from stdin: an A2UI message or a host control line.
    pub fn line(&mut self, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let Ok(value) = serde_json::from_str::<Value>(text) else {
            self.processor.process_str(text);
            self.flush();
            return;
        };
        match control::parse(&value) {
            Some(Ok(c)) => self.control(c),
            Some(Err(e)) => self.notice = Some(e),
            None => self.a2ui(&value),
        }
    }

    fn a2ui(&mut self, value: &Value) {
        let created = value.pointer("/createSurface/surfaceId").and_then(Value::as_str).map(str::to_owned);
        let deleted = value.pointer("/deleteSurface/surfaceId").and_then(Value::as_str).map(str::to_owned);
        if self.processor.process(value).is_ok() {
            if let Some(id) = created
                && !self.order.contains(&id)
            {
                match self.tomb.take() {
                    // rebuilt in place: same position, pin, focus and view state
                    Some((t, at, pinned)) if t == id => {
                        self.order.insert(at.min(self.order.len()), id.clone());
                        if pinned {
                            self.pinned.push(id);
                        }
                    }
                    tomb => {
                        if let Some((gone, _, _)) = tomb {
                            self.forget(&gone);
                        }
                        if !self.order.is_empty() {
                            self.fresh.insert(id.clone());
                        }
                        self.order.push(id);
                    }
                }
            }
            if let Some(id) = deleted {
                if let Some((gone, _, _)) = self.tomb.take() {
                    self.forget(&gone);
                }
                let at = self.order.iter().position(|s| *s == id).unwrap_or(self.order.len());
                let pinned = self.pinned.contains(&id);
                self.order.retain(|s| *s != id);
                self.pinned.retain(|s| *s != id);
                self.locals.retain(|(s, _, _), _| *s != id);
                self.tomb = Some((id, at, pinned));
            }
        }
        self.flush();
    }

    /// Drops what the pane kept for a surface that is gone for good.
    fn forget(&mut self, id: &str) {
        self.marks.remove(id);
        self.metas.remove(id);
        self.states.retain(|f, _| f.surface != id);
        self.asks.retain(|(s, _, _), _| s != id);
        if self.focus.as_ref().is_some_and(|f| f.surface == id) {
            self.focus = None;
        }
    }

    fn control(&mut self, c: Control) {
        match c {
            Control::Focus { surface, component } => {
                self.pending_focus = Some((surface, component));
                self.follow_focus = true;
            }
            Control::Notify { title, body } => {
                if self.opts.bell {
                    self.tty.push("\x07".into());
                }
                self.tty.push(format!("\x1b]9;{}\x07", clean(&body)));
                self.tty.push(format!("\x1b]777;notify;{};{}\x07", clean(&title), clean(&body)));
            }
            Control::Status(text) => self.status = text,
            Control::Fold { surface, folded } => {
                self.unfolded.remove(&surface);
                if folded {
                    self.folded.insert(surface);
                } else {
                    self.folded.remove(&surface);
                }
            }
            Control::ReadOnly { surface, read_only } => {
                if read_only {
                    self.read_only.insert(surface);
                } else {
                    self.read_only.remove(&surface);
                }
            }
            Control::Pin { surface, bottom } => {
                self.pinned.retain(|s| *s != surface);
                if bottom {
                    self.pinned.push(surface);
                }
            }
            Control::Place { surface, before } => {
                if self.order.contains(&surface) {
                    self.order.retain(|s| *s != surface);
                    let at = before.and_then(|b| self.order.iter().position(|s| *s == b)).unwrap_or(self.order.len());
                    self.order.insert(at, surface);
                }
            }
            Control::Copy(text) => self.copy(&text),
            Control::AskState { surface, component, value, state } => {
                let key = (surface, component, value);
                match state {
                    Some(s) => self.asks.insert(key, s),
                    None => self.asks.remove(&key),
                };
            }
            Control::Marks { surface, component, marks } => {
                self.marks.entry(surface).or_default().insert(component, marks);
            }
            Control::Meta { surface, kind, badge, when } => {
                if kind.is_empty() && when.is_empty() && badge.is_none() {
                    self.metas.remove(&surface);
                } else {
                    self.metas.insert(surface, Meta { kind, badge, when });
                }
            }
        }
    }

    // ---------- output ----------

    fn emit(&mut self, text: String) {
        if self.opts.stdout_is_tty {
            self.notice = Some(text);
        } else {
            self.out.push(text);
        }
    }

    /// Sends queued renderer → agent messages and performs queued effects.
    fn flush(&mut self) {
        for effect in self.processor.drain_effects() {
            if let Effect::OpenUrl(url) = effect {
                let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
                let _ = std::process::Command::new(opener)
                    .arg(&url)
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn();
            }
        }
        for message in self.processor.drain_outbox() {
            if let RendererMessage::Error(e) = &message {
                self.notice = Some(e.message.clone());
            }
            let mut json = message.to_json();
            let wants_model = match &message {
                RendererMessage::Action(a) => Some(a.surface_id.as_str()),
                RendererMessage::CallAgentFunction { surface_id, .. } => Some(surface_id.as_str()),
                _ => None,
            }
            .and_then(|id| self.processor.surface(id))
            .is_some_and(|s| s.send_data_model);
            if wants_model && let Some(o) = json.as_object_mut() {
                o.insert("metadata".into(), json!({ "a2uiRendererDataModel": self.processor.data_model_metadata() }));
            }
            self.emit(json.to_string());
        }
    }

    fn copy(&mut self, text: &str) {
        use base64::Engine;
        let b64 = base64::engine::general_purpose::STANDARD.encode(text);
        self.tty.push(format!("\x1b]52;c;{b64}\x07"));
        self.notice = Some("Copied.".into());
    }

    /// Writes a user's input: through the binding when the prop has one, else kept as the view's own state.
    fn set(&mut self, surface: &str, el: &El, prop: &str, value: Value) {
        match el.binding(prop).map(str::to_owned) {
            Some(path) => {
                if let Err(e) = self.processor.write(surface, &path, &Scope::root(), value.clone()) {
                    self.emit(RendererMessage::Error(e).to_json().to_string());
                } else {
                    // the focusables are as the last frame drew them: keys and pastes that arrive together (one
                    // read, no frame between) edit the value as it is now, not as it was drawn
                    for f in self.focusables.iter_mut().filter(|f| f.id.surface == surface) {
                        let bound: Vec<String> =
                            f.el.bindings
                                .iter()
                                .filter(|(_, b)| b.as_str() == Some(path.as_str()))
                                .map(|(k, _)| k.clone())
                                .collect();
                        for k in bound {
                            f.el.props.insert(k, value.clone());
                        }
                    }
                    if self.opts.data_changes {
                        let body = obj([
                            ("surfaceId", Value::String(surface.into())),
                            ("path", Value::String(path)),
                            ("value", value),
                        ]);
                        self.emit(line("dataModelChanged", body));
                    }
                }
            }
            None => {
                for f in self.focusables.iter_mut().filter(|f| f.id.surface == surface && f.el.key == el.key) {
                    f.el.props.insert(prop.into(), value.clone());
                }
                self.locals.insert((surface.into(), el.key.clone(), prop.into()), value);
            }
        }
    }

    /// Runs the action at `prop` of `el`; `files` (and files pasted into the surface's text areas) go in its context.
    fn act(&mut self, surface: &str, el: &El, prop: &str, mut files: Vec<Value>) {
        let Some((id, scope)) = self.instances.get(surface).and_then(|i| i.get(&el.key)).cloned() else { return };
        let Some(mut action) =
            self.processor.surface(surface).and_then(|s| s.component(&id)).and_then(|c| c.get(prop)).cloned()
        else {
            return;
        };
        for (f, st) in self.states.iter_mut() {
            if f.surface == surface && !st.files.is_empty() {
                files.extend(st.files.drain(..).filter_map(|p| files::info(&p)));
            }
        }
        if !files.is_empty()
            && let Some(event) = action.get_mut("event").and_then(Value::as_object_mut)
        {
            let ctx = event.entry("context").or_insert_with(|| Value::Object(Map::new()));
            if let Some(ctx) = ctx.as_object_mut() {
                ctx.insert("files".into(), Value::Array(files));
            }
        }
        // failures are queued as `error` messages
        let _ = self.processor.run_action(surface, &id, &action, &scope, None);
        self.flush();
    }

    // ---------- focus ----------

    fn current(&self) -> Option<Focusable> {
        let f = self.focus.as_ref()?;
        self.focusables.iter().find(|x| &x.id == f).cloned()
    }

    fn state_mut(&mut self, id: &FocusId) -> &mut ViewState {
        self.states.entry(id.clone()).or_default()
    }

    fn move_focus(&mut self, by: i32) {
        if self.focusables.is_empty() {
            return;
        }
        let n = self.focusables.len() as i32;
        let at = self.focus.as_ref().and_then(|f| self.focusables.iter().position(|x| &x.id == f));
        let next = match at {
            Some(i) => (i as i32 + by).clamp(0, n - 1),
            None => 0,
        };
        self.set_focus(self.focusables[next as usize].id.clone());
    }

    fn set_focus(&mut self, id: FocusId) {
        if let Some(old) = self.focus.clone()
            && old != id
        {
            self.state_mut(&old).editing = false;
        }
        self.focus = Some(id);
        self.follow_focus = true;
    }

    fn surface_jump(&mut self, by: i32) {
        let cur = self.focus.as_ref().map(|f| f.surface.clone());
        let surfaces: Vec<String> =
            self.order.iter().filter(|s| self.focusables.iter().any(|f| &f.id.surface == *s)).cloned().collect();
        if surfaces.is_empty() {
            return;
        }
        let at = cur.and_then(|c| surfaces.iter().position(|s| *s == c));
        let next = match at {
            Some(i) => (i as i32 + by).clamp(0, surfaces.len() as i32 - 1) as usize,
            None => 0,
        };
        let on = |f: &&Focusable| f.id.surface == surfaces[next];
        let hit = self.focusables.iter().filter(on).find(|f| !matches!(f.kind, Kind::Copy | Kind::Mark(_)));
        if let Some(f) = hit.or_else(|| self.focusables.iter().find(on)) {
            self.set_focus(f.id.clone());
        }
    }

    // ---------- keys ----------

    pub fn key(&mut self, k: KeyEvent) {
        self.key_inner(k);
        self.hover = None;
        self.sync_pointer();
    }

    fn key_inner(&mut self, k: KeyEvent) {
        if k.kind == KeyEventKind::Release {
            return;
        }
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        let alt = k.modifiers.contains(KeyModifiers::ALT);
        if ctrl && matches!(k.code, KeyCode::Char('c') | KeyCode::Char('d')) {
            self.close();
            return;
        }
        if self.ask.is_some() {
            self.ask_key(k);
            return;
        }
        let cur = self.current();
        let editing = cur.as_ref().is_some_and(|f| self.states.get(&f.id).is_some_and(|s| s.editing));
        if editing && let Some(f) = &cur {
            if self.opts.asks && alt && k.code == KeyCode::Char('?') {
                self.open_ask_on_focus();
                return;
            }
            self.edit_key(f, k);
            return;
        }
        match k.code {
            KeyCode::Esc => {
                self.ask_mode = false;
                return;
            }
            KeyCode::Char('q') => {
                self.close();
                return;
            }
            KeyCode::Tab => return self.move_focus(1),
            KeyCode::BackTab => return self.move_focus(-1),
            KeyCode::Char(']') => return self.surface_jump(1),
            KeyCode::Char('[') => return self.surface_jump(-1),
            KeyCode::PageDown => return self.scroll_by(self.view_h - 2),
            KeyCode::PageUp => return self.scroll_by(-(self.view_h - 2)),
            KeyCode::End | KeyCode::Char('G') => {
                self.scroll = i32::MAX / 2;
                self.new_cards = 0;
                self.follow_focus = false;
                return;
            }
            KeyCode::Home | KeyCode::Char('g') => {
                self.scroll = 0;
                self.follow_focus = false;
                return;
            }
            KeyCode::Char('?') if self.opts.asks => return self.open_ask_on_focus(),
            KeyCode::Char('A') if self.opts.asks => {
                self.ask_mode = !self.ask_mode;
                return;
            }
            KeyCode::Char('A') => return self.press_labelled("Accept all"),
            KeyCode::Char('C') => return self.copy_surface_code(),
            _ => {}
        }
        let Some(f) = cur else {
            if matches!(k.code, KeyCode::Down | KeyCode::Right | KeyCode::Enter) {
                self.move_focus(1);
            }
            return;
        };
        let surface = f.id.surface.clone();
        let st = self.states.get(&f.id).cloned().unwrap_or_default();
        match (&f.kind, k.code) {
            (Kind::Button, KeyCode::Enter | KeyCode::Char(' ')) => self.act(&surface, &f.el, "action", Vec::new()),
            (Kind::Show, KeyCode::Enter | KeyCode::Char(' ')) => {
                self.unfolded.insert(surface);
            }
            (Kind::Segmented(values), KeyCode::Left) => {
                let c = st.cursor.min(values.len().saturating_sub(1));
                if c == 0 {
                    self.move_focus(-1);
                } else {
                    self.state_mut(&f.id).cursor = c - 1;
                }
            }
            (Kind::Segmented(values), KeyCode::Right) => {
                let c = st.cursor.min(values.len().saturating_sub(1));
                if c + 1 >= values.len() {
                    self.move_focus(1);
                } else {
                    self.state_mut(&f.id).cursor = c + 1;
                }
            }
            (Kind::Segmented(values), KeyCode::Enter | KeyCode::Char(' ')) => {
                if let Some(v) = values.get(st.cursor).cloned() {
                    self.set(&surface, &f.el, "value", Value::String(v));
                }
            }
            (Kind::Question(parts), code) => self.question_key(&f, parts, &st, code),
            (Kind::Field { .. }, KeyCode::Enter) => {
                let n = f.el.str("value").chars().count();
                let s = self.state_mut(&f.id);
                s.editing = true;
                s.caret = n;
            }
            (Kind::Tag, KeyCode::Enter | KeyCode::Backspace | KeyCode::Delete) => {
                self.act(&surface, &f.el, "onRemove", Vec::new())
            }
            (Kind::Copy, KeyCode::Enter | KeyCode::Char(' ')) => {
                let code = f.el.str("code").to_owned();
                self.copy(&code);
            }
            (Kind::CheckBox, KeyCode::Enter | KeyCode::Char(' ')) => {
                let v = !f.el.flag("value");
                self.set(&surface, &f.el, "value", Value::Bool(v));
            }
            (Kind::Mark(_), KeyCode::Left) => {
                let s = self.state_mut(&f.id);
                s.cursor = s.cursor.saturating_sub(1);
            }
            (Kind::Mark(_), KeyCode::Right) => {
                let n = self.marks.get(&surface).and_then(|m| m.get(&f.el.id)).map_or(0, Vec::len);
                let s = self.state_mut(&f.id);
                s.cursor = (s.cursor + 1).min(n.saturating_sub(1));
            }
            (Kind::Mark(_), KeyCode::Enter) => {
                let mark =
                    self.marks.get(&surface).and_then(|m| m.get(&f.el.id)).and_then(|m| m.get(st.cursor)).cloned();
                if let Some(m) = mark {
                    let body = obj([
                        ("surfaceId", Value::String(surface.clone())),
                        ("componentId", Value::String(f.el.id.clone())),
                        ("id", Value::String(m.id)),
                    ]);
                    self.emit(line("mark", body));
                }
            }
            (Kind::Drop, KeyCode::Enter) => {
                self.notice = Some("Paste a file's path here (⌘V), or drop the file on the pane.".into())
            }
            (_, KeyCode::Left | KeyCode::Up) => self.move_focus(-1),
            (_, KeyCode::Right | KeyCode::Down) => self.move_focus(1),
            _ => {}
        }
    }

    fn question_key(&mut self, f: &Focusable, parts: &[String], st: &ViewState, code: KeyCode) {
        let surface = f.id.surface.clone();
        let c = st.cursor.min(parts.len().saturating_sub(1));
        let part = parts.get(c).cloned().unwrap_or_default();
        match code {
            KeyCode::Up => {
                if c == 0 {
                    self.move_focus(-1)
                } else {
                    self.state_mut(&f.id).cursor = c - 1
                }
            }
            KeyCode::Down => {
                if c + 1 >= parts.len() {
                    self.move_focus(1)
                } else {
                    self.state_mut(&f.id).cursor = c + 1
                }
            }
            KeyCode::Right if !matches!(part.as_str(), "other" | "more" | "moretext" | "key") => {
                self.state_mut(&f.id).open = Some(part);
            }
            KeyCode::Left => {
                self.state_mut(&f.id).open = None;
            }
            KeyCode::Char(' ') | KeyCode::Enter => match part.as_str() {
                "key" => self.submit(&surface, &f.el),
                "other" => {
                    self.pick(&surface, &f.el, "other");
                    let n = f.el.str("otherText").chars().count();
                    let s = self.state_mut(&f.id);
                    s.editing = true;
                    s.caret = n;
                }
                // Tell me more with its own field: picking it opens the field (the next part) for typing
                "more" if has_more_text(&f.el) => {
                    if !is_picked(&f.el, "more") {
                        self.pick(&surface, &f.el, "more");
                    }
                    let n = f.el.str("moreText").chars().count();
                    let s = self.state_mut(&f.id);
                    s.cursor = c + 1;
                    s.editing = true;
                    s.caret = n;
                }
                "moretext" => {
                    let n = f.el.str("moreText").chars().count();
                    let s = self.state_mut(&f.id);
                    s.editing = true;
                    s.caret = n;
                }
                p => {
                    let p = p.to_owned();
                    let picked =
                        f.el.props
                            .get("value")
                            .and_then(Value::as_array)
                            .is_some_and(|v| v.iter().any(|x| x == p.as_str()));
                    // Space picks (toggles in a multiple question); Enter answers with the focused option picked, as
                    // the key bar says
                    if code == KeyCode::Char(' ') || !picked {
                        self.pick(&surface, &f.el, &p);
                    }
                    if code == KeyCode::Enter && parts.iter().any(|x| x == "key") {
                        let el = self.current().map_or_else(|| f.el.clone(), |c| c.el);
                        self.submit(&surface, &el);
                    }
                }
            },
            _ => {}
        }
    }

    /// Picks an option of a Question: one at a time unless it is `multiple`.
    fn pick(&mut self, surface: &str, el: &El, id: &str) {
        let mut value: Vec<String> = match el.props.get("value") {
            Some(Value::Array(a)) => a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect(),
            _ => Vec::new(),
        };
        if el.flag("multiple") && id != "more" {
            value.retain(|v| v != "more");
            if let Some(i) = value.iter().position(|v| v == id) {
                value.remove(i);
            } else {
                value.push(id.to_owned());
            }
        } else {
            value = vec![id.to_owned()];
        }
        self.set(surface, el, "value", Value::Array(value.into_iter().map(Value::String).collect()));
    }

    fn submit(&mut self, surface: &str, el: &El) {
        if el.binding("status").is_some() {
            self.set(surface, el, "status", Value::String("answered".into()));
        }
        self.act(surface, el, "onSubmit", Vec::new());
    }

    fn edit_key(&mut self, f: &Focusable, k: KeyEvent) {
        let surface = f.id.surface.clone();
        let st = self.states.get(&f.id).cloned().unwrap_or_default();
        let (prop, multiline) = match &f.kind {
            // a Question's field: Tell me more's when that part has the cursor, else Other's
            Kind::Question(parts) if parts.get(st.cursor).is_some_and(|p| p == "moretext") => ("moreText", false),
            Kind::Question(_) => ("otherText", false),
            Kind::Field { multiline } => ("value", *multiline),
            _ => return,
        };
        let mut chars: Vec<char> = f.el.str(prop).chars().collect();
        let mut caret = st.caret.min(chars.len());
        let alt = k.modifiers.contains(KeyModifiers::ALT) || k.modifiers.contains(KeyModifiers::SHIFT);
        let mut changed = false;
        match k.code {
            KeyCode::Esc => {
                self.state_mut(&f.id).editing = false;
                return;
            }
            KeyCode::Tab => {
                self.state_mut(&f.id).editing = false;
                return self.move_focus(1);
            }
            KeyCode::BackTab => {
                self.state_mut(&f.id).editing = false;
                return self.move_focus(-1);
            }
            KeyCode::Enter if multiline && alt => {
                chars.insert(caret, '\n');
                caret += 1;
                changed = true;
            }
            KeyCode::Enter => {
                self.state_mut(&f.id).editing = false;
                match &f.kind {
                    Kind::Field { .. } => self.move_focus(1),
                    // a Question's field keeps its text; the send key is next
                    Kind::Question(parts) => {
                        if let Some(k) = parts.iter().position(|p| p == "key") {
                            self.state_mut(&f.id).cursor = k;
                        }
                    }
                    _ => {}
                }
                return;
            }
            KeyCode::Char(c) if !k.modifiers.contains(KeyModifiers::CONTROL) => {
                chars.insert(caret, c);
                caret += 1;
                changed = true;
            }
            KeyCode::Char('u') => {
                chars.drain(..caret);
                caret = 0;
                changed = true;
            }
            KeyCode::Backspace if caret > 0 => {
                chars.remove(caret - 1);
                caret -= 1;
                changed = true;
            }
            KeyCode::Delete if caret < chars.len() => {
                chars.remove(caret);
                changed = true;
            }
            KeyCode::Left => caret = caret.saturating_sub(1),
            KeyCode::Right => caret = (caret + 1).min(chars.len()),
            KeyCode::Home => caret = 0,
            KeyCode::End => caret = chars.len(),
            KeyCode::Up | KeyCode::Down if multiline => {
                let text: String = chars.iter().collect();
                let lines = widgets::wrap_field(&text, (f.w - 4).max(1));
                let (row, col) = widgets::caret_at(&lines, caret);
                let target = if k.code == KeyCode::Up { row - 1 } else { row + 1 };
                if target >= 0 && (target as usize) < lines.len() {
                    let (t, start) = &lines[target as usize];
                    let mut n = 0;
                    let mut wsum = 0;
                    for ch in t.chars() {
                        let cw = width(&ch.to_string());
                        if wsum + cw > col {
                            break;
                        }
                        wsum += cw;
                        n += 1;
                    }
                    caret = start + n;
                }
            }
            _ => {}
        }
        self.state_mut(&f.id).caret = caret;
        if changed {
            let text: String = chars.iter().collect();
            if prop == "otherText"
                && !f.el.props.get("value").and_then(Value::as_array).is_some_and(|v| v.iter().any(|x| x == "other"))
            {
                self.pick(&surface, &f.el, "other");
            }
            self.set(&surface, &f.el, prop, Value::String(text));
        }
    }

    fn press_labelled(&mut self, label: &str) {
        let surface = self.focus.as_ref().map(|f| f.surface.clone());
        let hit = self
            .focusables
            .iter()
            .find(|f| {
                f.kind == Kind::Button && f.el.label() == label && surface.as_ref().is_none_or(|s| *s == f.id.surface)
            })
            .cloned();
        if let Some(f) = hit {
            self.act(&f.id.surface, &f.el, "action", Vec::new());
        }
    }

    fn copy_surface_code(&mut self) {
        let surface = self.focus.as_ref().map(|f| f.surface.clone());
        let code = self
            .focusables
            .iter()
            .find(|f| f.kind == Kind::Copy && surface.as_ref().is_none_or(|s| *s == f.id.surface))
            .map(|f| f.el.str("code").to_owned());
        if let Some(code) = code {
            self.copy(&code);
        }
    }

    fn close(&mut self) {
        if self.pointer_help {
            self.pointer_help = false;
            self.tty.push("\x1b]22;default\x07".into());
        }
        if self.opts.data_changes {
            self.emit(line("close", json!({})));
        }
        self.quit = true;
    }

    fn scroll_by(&mut self, by: i32) {
        self.scroll = (self.scroll + by).clamp(0, (self.content_h - self.view_h).max(0));
        self.follow_focus = false;
    }

    // ---------- paste and pointer ----------

    pub fn paste(&mut self, text: &str) {
        if let Some(a) = &mut self.ask {
            let mut chars: Vec<char> = a.text.chars().collect();
            let ins: Vec<char> = text.replace('\n', " ").chars().collect();
            let at = a.caret.min(chars.len());
            chars.splice(at..at, ins.iter().copied());
            a.caret = at + ins.len();
            a.text = chars.into_iter().collect();
            return;
        }
        let Some(f) = self.current() else { return };
        let surface = f.id.surface.clone();
        let paths = files::paths(text);
        match &f.kind {
            Kind::Drop if !paths.is_empty() => {
                let infos: Vec<Value> = paths.iter().filter_map(|p| files::info(p)).collect();
                self.act(&surface, &f.el, "onFiles", infos);
            }
            Kind::Drop => self.notice = Some("That isn't a file's path.".into()),
            Kind::Field { multiline: true } if !paths.is_empty() => {
                let names: Vec<String> = paths.iter().map(|p| p.rsplit('/').next().unwrap_or(p).to_owned()).collect();
                let st = self.state_mut(&f.id);
                for p in paths {
                    if !st.files.contains(&p) {
                        st.files.push(p);
                    }
                }
                self.notice = Some(format!("Attached {}: it goes with this card's next action.", names.join(", ")));
            }
            Kind::Field { .. } | Kind::Question(_) => {
                let editing_other = matches!(f.kind, Kind::Question(_));
                if editing_other || matches!(f.kind, Kind::Field { .. }) {
                    let cursor = self.states.get(&f.id).map_or(0, |s| s.cursor);
                    let on_more =
                        matches!(&f.kind, Kind::Question(p) if p.get(cursor).is_some_and(|p| p == "moretext"));
                    let prop = if on_more {
                        "moreText"
                    } else if editing_other {
                        "otherText"
                    } else {
                        "value"
                    };
                    let n = f.el.str(prop).chars().count();
                    let st = self.state_mut(&f.id);
                    if !st.editing {
                        st.editing = true;
                        st.caret = n;
                    }
                    for ch in text.chars() {
                        let code = if ch == '\n' { KeyCode::Enter } else { KeyCode::Char(ch) };
                        let mods = if ch == '\n' { KeyModifiers::ALT } else { KeyModifiers::NONE };
                        let cur = self.current().unwrap_or(f.clone());
                        self.edit_key(&cur, KeyEvent::new(code, mods));
                    }
                }
            }
            _ => {}
        }
    }

    pub fn mouse(&mut self, m: MouseEvent) {
        let (x, y) = (m.column as i32, m.row as i32);
        // ⌥ points and asks (the documented key); ⌃ works too, unannounced, for a terminal that keeps ⌥-click.
        // Measured in Ghostty, Rex and Tern: ⌥ and ⌃ reach the app on clicks and on motion; Shift (the terminal's
        // selection) and ⌘ never do
        let asking = self.opts.asks && m.modifiers.intersects(KeyModifiers::ALT | KeyModifiers::CONTROL);
        match m.kind {
            MouseEventKind::ScrollDown => self.scroll_by(3),
            MouseEventKind::ScrollUp => self.scroll_by(-3),
            MouseEventKind::Down(MouseButton::Left) if asking => {
                self.hover = None;
                self.ask_at(x, y);
            }
            MouseEventKind::Down(MouseButton::Left) => self.click(x, y),
            MouseEventKind::Moved | MouseEventKind::Drag(_) => {
                self.hover = if asking { self.askable_at(x, y) } else { None };
            }
            _ => {}
        }
        self.sync_pointer();
    }

    /// The innermost element a point-and-ask at (x, y) lands on.
    fn askable_at(&self, x: i32, y: i32) -> Option<Askable> {
        self.askables.iter().rev().find(|a| a.x <= x && x < a.x + a.w && a.y <= y && y < a.y + a.h).cloned()
    }

    /// Opens the ask field on the element at (x, y), as a click in ask mode does.
    fn ask_at(&mut self, x: i32, y: i32) {
        if let Some(a) = self.askable_at(x, y) {
            self.ask_mode = false;
            self.ask = Some(AskOpen { target: a, text: String::new(), caret: 0 });
        }
    }

    /// The pointer takes the help shape (OSC 22) while a click would ask: in ask mode, or with ⌥ held over an
    /// element. A hint only: Ghostty, Rex and Tern take the sequence and show nothing, so the cue is the tint and the
    /// key bar.
    fn sync_pointer(&mut self) {
        let help = self.opts.asks && self.ask.is_none() && (self.ask_mode || self.hover.is_some());
        if help != self.pointer_help {
            self.pointer_help = help;
            self.tty.push(format!("\x1b]22;{}\x07", if help { "help" } else { "default" }));
        }
    }

    fn click(&mut self, x: i32, y: i32) {
        let inside = |r: (i32, i32, i32, i32)| r.0 <= x && x < r.0 + r.2 && r.1 <= y && y < r.1 + r.3;
        if self.ask.is_some() {
            self.ask = None;
            return;
        }
        if self.ask_mode {
            self.ask_at(x, y);
            return;
        }
        let Some(f) = self.focusables.iter().rev().find(|f| inside((f.x, f.y, f.w, f.h))).cloned() else { return };
        self.set_focus(f.id.clone());
        self.follow_focus = false;
        let surface = f.id.surface.clone();
        match &f.kind {
            Kind::Button => self.act(&surface, &f.el, "action", Vec::new()),
            Kind::Show => {
                self.unfolded.insert(surface);
            }
            Kind::CheckBox => {
                let v = !f.el.flag("value");
                self.set(&surface, &f.el, "value", Value::Bool(v));
            }
            Kind::Segmented(values) => {
                let value = self
                    .askables
                    .iter()
                    .find(|a| {
                        a.surface == surface
                            && a.el.key == f.el.key
                            && a.value.is_some()
                            && inside((a.x, a.y, a.w, a.h))
                    })
                    .and_then(|a| a.value.clone());
                if let Some(v) = value {
                    if let Some(i) = values.iter().position(|x| *x == v) {
                        self.state_mut(&f.id).cursor = i;
                    }
                    self.set(&surface, &f.el, "value", Value::String(v));
                }
            }
            Kind::Question(parts) => {
                let value = self
                    .askables
                    .iter()
                    .find(|a| {
                        a.surface == surface
                            && a.el.key == f.el.key
                            && a.value.is_some()
                            && inside((a.x, a.y, a.w, a.h))
                    })
                    .and_then(|a| a.value.clone());
                if let Some(v) = value {
                    if let Some(i) = parts.iter().position(|p| *p == v) {
                        self.state_mut(&f.id).cursor = i;
                    }
                    match v.as_str() {
                        "key" => self.submit(&surface, &f.el),
                        "other" => {
                            self.pick(&surface, &f.el, "other");
                            let n = f.el.str("otherText").chars().count();
                            let s = self.state_mut(&f.id);
                            s.editing = true;
                            s.caret = n;
                        }
                        // Tell me more's field, or Tell me more with a field: type into it
                        "moretext" | "more" if has_more_text(&f.el) => {
                            if !is_picked(&f.el, "more") {
                                self.pick(&surface, &f.el, "more");
                            }
                            let at = parts.iter().position(|p| p == "more").map_or(0, |i| i + 1);
                            let n = f.el.str("moreText").chars().count();
                            let s = self.state_mut(&f.id);
                            s.cursor = at;
                            s.editing = true;
                            s.caret = n;
                        }
                        other => {
                            let other = other.to_owned();
                            self.pick(&surface, &f.el, &other);
                        }
                    }
                }
            }
            Kind::Field { .. } => {
                let n = f.el.str("value").chars().count();
                let s = self.state_mut(&f.id);
                s.editing = true;
                s.caret = n;
            }
            Kind::Copy => {
                let code = f.el.str("code").to_owned();
                self.copy(&code);
            }
            _ => {}
        }
    }

    // ---------- point and ask ----------

    fn open_ask_on_focus(&mut self) {
        let Some(f) = self.current() else { return };
        let st = self.states.get(&f.id).cloned().unwrap_or_default();
        let value = match &f.kind {
            Kind::Segmented(v) => v.get(st.cursor).cloned(),
            Kind::Question(p) => {
                p.get(st.cursor).cloned().filter(|p| !matches!(p.as_str(), "other" | "more" | "moretext" | "key"))
            }
            _ => None,
        };
        let target = self
            .askables
            .iter()
            .rev()
            .find(|a| a.surface == f.id.surface && a.el.key == f.el.key && a.value == value)
            .cloned()
            .unwrap_or_else(|| Askable {
                surface: f.id.surface.clone(),
                el: f.el.clone(),
                value: None,
                label: views::ask_label(&f.el),
                x: f.x,
                y: f.y,
                w: f.w,
                h: f.h,
            });
        self.ask = Some(AskOpen { target, text: String::new(), caret: 0 });
    }

    fn ask_key(&mut self, k: KeyEvent) {
        let Some(a) = &mut self.ask else { return };
        let mut chars: Vec<char> = a.text.chars().collect();
        match k.code {
            KeyCode::Esc => {
                self.ask = None;
                return;
            }
            KeyCode::Enter => {
                let a = self.ask.take().expect("ask is open");
                if !a.text.trim().is_empty() {
                    self.send_ask(a);
                }
                return;
            }
            KeyCode::Char(c) if !k.modifiers.contains(KeyModifiers::CONTROL) => {
                chars.insert(a.caret.min(chars.len()), c);
                a.caret += 1;
            }
            KeyCode::Backspace if a.caret > 0 => {
                a.caret -= 1;
                chars.remove(a.caret);
            }
            KeyCode::Left => a.caret = a.caret.saturating_sub(1),
            KeyCode::Right => a.caret = (a.caret + 1).min(chars.len()),
            KeyCode::Home => a.caret = 0,
            KeyCode::End => a.caret = chars.len(),
            _ => {}
        }
        a.text = chars.into_iter().collect();
    }

    fn send_ask(&mut self, a: AskOpen) {
        let t = &a.target;
        let scope_path = self
            .instances
            .get(&t.surface)
            .and_then(|i| i.get(&t.el.key))
            .map(|(_, scope)| scope.path.clone())
            .unwrap_or_default();
        let mut body = Map::new();
        body.insert("surfaceId".into(), Value::String(t.surface.clone()));
        body.insert("componentId".into(), Value::String(t.el.id.clone()));
        body.insert("type".into(), Value::String(t.el.name.clone()));
        if !scope_path.is_empty() && scope_path != "/" {
            body.insert("path".into(), Value::String(scope_path));
        }
        if let Some(v) = &t.value {
            body.insert("value".into(), Value::String(v.clone()));
        }
        body.insert("label".into(), Value::String(t.label.clone()));
        body.insert("text".into(), Value::String(a.text.trim().to_owned()));
        self.emit(line("ask", Value::Object(body)));
        self.asks.insert((t.surface.clone(), t.el.id.clone(), t.value.clone()), AskState::Asked);
    }

    // ---------- drawing ----------

    fn apply_locals(&self, surface: &str, el: &mut El) {
        for ((s, k, p), v) in &self.locals {
            if s == surface && *k == el.key {
                el.props.insert(p.clone(), v.clone());
            }
        }
        for (_, kids) in el.slots.iter_mut() {
            for kid in kids {
                self.apply_locals(surface, kid);
            }
        }
    }

    /// Draws one surface on a scratch screen `w` wide; returns it with its height.
    fn draw_surface(&mut self, sid: &str, x: i32, w: i32) -> Option<(Screen, i32, Vec<Focusable>, Vec<Askable>)> {
        let surface = self.processor.surface(sid)?;
        let (mut el, inst) = a2ui::tree(&self.processor, surface)?;
        self.apply_locals(sid, &mut el);
        self.instances.insert(sid.to_owned(), inst);
        let mut s = Screen::new(self.w, 1200, self.look.scheme, self.look.depth, self.look.base);
        s.round = self.look.round;
        s.nerd = self.look.nerd;
        s.rich = matches!(self.opts.graphics, Graphics::Kitty { .. });
        let no_marks = HashMap::new();
        let marks = self.marks.get(sid).unwrap_or(&no_marks);
        let folded = self.folded.contains(sid) && !self.unfolded.contains(sid);
        let read_only = self.read_only.contains(sid);
        let mut cx = Cx::new(sid, self.focus.as_ref(), &self.states, &self.asks, marks, read_only);
        // the eyebrow (a meta control line) takes the row above the card
        let top = match self.metas.get(sid) {
            Some(m) => {
                let badge = m.badge.as_ref().map(|(label, tone)| (label.as_str(), widgets::tone_of(tone)));
                widgets::eyebrow(&mut s, x, 0, w, &m.kind, badge, &m.when);
                1
            }
            None => 0,
        };
        let h = top
            + if folded {
                widgets::card_frame(&mut s, x, top, w, 1, None);
                let c = s.fgc(Tok::FgSubtle, None);
                s.put(x + 3, top + 1, "▸", c, Bg::Keep, Attrs::NONE);
                let title = el.label();
                let c = s.fgc(Tok::Fg, None);
                let shown: String = title.chars().take((w - 18).max(0) as usize).collect();
                s.put(x + 5, top + 1, &shown, c, Bg::Keep, Attrs::BOLD);
                let show = FocusId { surface: sid.to_owned(), key: "__show".into() };
                let focused = self.focus.as_ref() == Some(&show);
                let kx = x + w - 10;
                let st = if focused { KeyState::Focused } else { KeyState::Default };
                let kw = widgets::key(&mut s, kx, top + 1, "Show", KeyVariant::Ghost, st, "", None);
                if !read_only {
                    cx.focusables.push(Focusable {
                        id: show,
                        el: El { key: "__show".into(), ..el.clone() },
                        kind: Kind::Show,
                        x: kx,
                        y: top + 1,
                        w: kw,
                        h: 1,
                    });
                }
                3
            } else {
                views::draw(&mut cx, &mut s, &el, x, top, w)
            };
        views::draw_markers(&mut s, &cx.markers);
        let (f, a) = (cx.focusables, cx.askables);
        Some((s, h, f, a))
    }

    fn keys(&self) -> (KeyList, Vec<(String, String)>) {
        let mut right: Vec<(String, String)> = Vec::new();
        if self.new_cards > 0 {
            let n = self.new_cards;
            right.push(("End".into(), format!("{n} new card{} ↓", if n == 1 { "" } else { "s" })));
        }
        right.push(("q".into(), "close".into()));
        if self.ask.is_some() {
            return (vec![("Enter", "ask".into()), ("Esc", "cancel".into())], vec![("q".into(), "close".into())]);
        }
        let cur = self.current();
        let editing = cur.as_ref().is_some_and(|f| self.states.get(&f.id).is_some_and(|s| s.editing));
        let left: Vec<(&'static str, &'static str)> = match cur.as_ref().map(|f| &f.kind) {
            Some(Kind::Field { multiline }) if editing => {
                let mut v = vec![("Tab", "next"), ("⇧Tab", "back")];
                v.push(if *multiline { ("⌥Enter", "new line") } else { ("Enter", "keep") });
                v.push(("Esc", "leave the field"));
                v
            }
            Some(Kind::Question(_)) if editing => vec![("Tab", "next"), ("Enter", "keep"), ("Esc", "leave the field")],
            Some(Kind::Field { .. }) => vec![("Tab", "next"), ("⇧Tab", "back"), ("Enter", "edit")],
            Some(Kind::Button) => {
                let mut v = vec![("←→", "key"), ("Enter", "press")];
                if self
                    .focusables
                    .iter()
                    .any(|f| f.kind == Kind::Copy && cur.as_ref().is_some_and(|c| c.id.surface == f.id.surface))
                {
                    v.push(("C", "copy the command"));
                }
                v
            }
            Some(Kind::Segmented(_)) => vec![("←→", "pick"), ("Space", "choose"), ("Tab", "next")],
            // the send key asks while Tell me more (with its field) is the pick
            Some(Kind::Question(_))
                if cur.as_ref().is_some_and(|f| has_more_text(&f.el) && is_picked(&f.el, "more")) =>
            {
                vec![("↑↓", "option"), ("Space", "pick"), ("Enter", "ask")]
            }
            // Enter before → open: a narrow bar drops open first
            Some(Kind::Question(_)) => vec![("↑↓", "option"), ("Space", "pick"), ("Enter", ""), ("→", "open")],
            Some(Kind::Drop) => vec![("⌘V", "paste a path"), ("Tab", "next")],
            Some(Kind::Mark(_)) => vec![("←→", "mark"), ("Enter", "open its card")],
            Some(Kind::Copy) => vec![("Enter", "copy"), ("Tab", "next")],
            Some(Kind::Tag) => vec![("Enter", "remove"), ("Tab", "next")],
            Some(Kind::CheckBox) => vec![("Space", "toggle"), ("Tab", "next")],
            Some(Kind::Show) => vec![("Enter", "show"), ("Tab", "next")],
            None => vec![("Tab", "next")],
        };
        let mut left: KeyList = left.into_iter().map(|(k, what)| (k, what.to_owned())).collect();
        // Enter on a Question sends with its key's label (submitLabel, else Send answer)
        if let Some(f) = cur.as_ref().filter(|f| matches!(f.kind, Kind::Question(_)))
            && let Some(enter) = left.iter_mut().find(|(_, what)| what.is_empty())
        {
            enter.1 = horizon_tui::views::submit_label(&f.el, false).to_lowercase();
        }
        if self.opts.asks && !editing {
            left.push(("?", "ask".into()));
            // last, so a narrow bar drops it first
            left.push(("⌥click", "ask about it".into()));
        }
        (left, right)
    }

    /// Draws the pane. Call after input; the focus settles over two frames when it had to move.
    pub fn frame(&mut self) -> Screen {
        let first = self.frame_once();
        let valid = self.focus.as_ref().is_some_and(|f| self.focusables.iter().any(|x| &x.id == f));
        if (valid || self.focusables.is_empty()) && self.pending_focus.is_none() {
            return first;
        }
        if let Some((surface, component)) = self.pending_focus.take() {
            let hit = self
                .focusables
                .iter()
                .find(|f| f.id.surface == surface && component.as_ref().is_none_or(|c| *c == f.el.id))
                .map(|f| f.id.clone());
            if let Some(id) = hit {
                self.set_focus(id);
            }
        }
        if !self.focus.as_ref().is_some_and(|f| self.focusables.iter().any(|x| &x.id == f)) {
            // the first thing to answer, in the surface that had the focus when it is still there (a rebuilt card);
            // not a copy key or a mark when anything else can take the focus
            let surface = self.focus.as_ref().map(|f| f.surface.clone());
            let answerable = |f: &&Focusable| !matches!(f.kind, Kind::Copy | Kind::Mark(_));
            let mine = |f: &&Focusable| Some(&f.id.surface) == surface.as_ref();
            let first = (self.focusables.iter().filter(mine).find(answerable))
                .or_else(|| self.focusables.iter().find(mine))
                .or_else(|| self.focusables.iter().find(answerable));
            self.focus = first.or(self.focusables.first()).map(|f| f.id.clone());
        }
        self.frame_once()
    }

    /// The rich mode: a card's chrome as a picture `cols` x `rows` cells, shown at `row` from its row `src_row`
    /// for `shown` rows (0: scrolled out). The PNG is drawn again only when the chrome changed.
    #[allow(clippy::too_many_arguments)]
    fn picture(
        &mut self,
        key: &str,
        shapes: &[Shape],
        cols: i32,
        rows: i32,
        row: i32,
        src_row: i32,
        shown: i32,
    ) -> Option<Picture> {
        let Graphics::Kitty { cell_px } = self.opts.graphics else { return None };
        if shapes.is_empty() {
            self.pngs.remove(key);
            return None;
        }
        let svg = chrome::svg(shapes, cols, rows, cell_px);
        let hash = chrome::fingerprint(&svg);
        let png = match self.pngs.get(key) {
            Some((h, png)) if *h == hash => png.clone(),
            _ => {
                let png = Rc::new(chrome::png(&svg)?);
                self.pngs.insert(key.to_owned(), (hash, png.clone()));
                png
            }
        };
        Some(Picture { key: key.to_owned(), hash, png, col: 0, row, src_row, cols, rows: shown.max(0), cell: cell_px })
    }

    fn frame_once(&mut self) -> Screen {
        let (w, h) = (self.w.max(20), self.h.max(6));
        let mx = if w >= 70 { 2 } else { 1 };
        let cw = w - 2 * mx - 1;
        let order: Vec<String> = self.order.iter().filter(|s| !self.pinned.contains(s)).cloned().collect();
        let pinned: Vec<String> = self.pinned.iter().filter(|s| self.order.contains(s)).cloned().collect();
        let mut parts = Vec::new();
        let mut tops = Vec::new();
        let mut y = 0;
        for sid in &order {
            if let Some((s, sh, f, a)) = self.draw_surface(sid, mx, cw) {
                tops.push((sid.clone(), y));
                parts.push((s, sh, y, f, a));
                y += sh + 1;
            }
        }
        let content_h = (y - 1).max(0);
        let mut pins = Vec::new();
        let mut pin_h = 0;
        for sid in &pinned {
            if let Some((s, sh, f, a)) = self.draw_surface(sid, mx, cw) {
                pins.push((sid.clone(), s, sh, f, a));
                pin_h += sh + 1;
            }
        }
        let status_line = self.status.clone().or(self.notice.clone());
        let status_rows = i32::from(status_line.is_some());
        let view_h = (h - 1 - status_rows - pin_h).max(1);
        self.view_h = view_h;
        self.content_h = content_h;
        // focus into view
        let focus_rect = self.focus.as_ref().and_then(|fid| {
            parts.iter().find_map(|(_, _, top, f, _)| {
                f.iter().find(|x| &x.id == fid).map(|x| (top + x.y - 1, top + x.y + x.h + 1))
            })
        });
        if self.follow_focus
            && let Some((a, b)) = focus_rect
        {
            if a < self.scroll {
                self.scroll = a.max(0);
            } else if b > self.scroll + view_h {
                self.scroll = (b - view_h).min(a.max(0));
            }
        }
        self.scroll = self.scroll.clamp(0, (content_h - view_h).max(0));
        for (sid, top) in &tops {
            if self.fresh.remove(sid) && *top >= self.scroll + view_h {
                self.new_cards += 1;
            }
        }
        if self.scroll + view_h >= content_h {
            self.new_cards = 0;
        }
        // compose
        let mut screen = Screen::new(w, h, self.look.scheme, self.look.depth, self.look.base);
        screen.round = self.look.round;
        screen.nerd = self.look.nerd;
        let mut focusables = Vec::new();
        let mut askables = Vec::new();
        let mut pictures = Vec::new();
        for ((mut s, sh, top, f, a), (sid, _)) in parts.into_iter().zip(&tops) {
            let from = (self.scroll - top).max(0);
            let at = top - self.scroll;
            let shown = if at + sh > 0 && at < view_h { (sh - from).min(view_h - at.max(0)) } else { 0 };
            let shapes = std::mem::take(&mut s.chrome);
            if let Some(p) = self.picture(sid, &shapes, w, sh, at.max(0), from, shown) {
                pictures.push(p);
            }
            if at + sh > 0 && at < view_h {
                let mut clip = s;
                clip.h = (from + (view_h - at.max(0))).min(clip.h);
                clip.cells.truncate((clip.w * clip.h) as usize);
                clip.regions.clear();
                screen.blit(&clip, 0, at.max(0), from);
            }
            for mut x in f {
                x.y += at;
                focusables.push(x);
            }
            for mut x in a {
                x.y += at;
                askables.push(x);
            }
        }
        if content_h > view_h {
            let size = (view_h * view_h / content_h.max(1)).max(1);
            let start = self.scroll * view_h / content_h.max(1);
            widgets::scrollbar(&mut screen, w - 1, 0, view_h, start, size);
        }
        let mut py = view_h;
        for (sid, mut s, sh, f, a) in pins {
            screen.fill(0, py, w, sh + 1, None);
            let shapes = std::mem::take(&mut s.chrome);
            if let Some(p) = self.picture(&format!("pin:{sid}"), &shapes, w, sh, py + 1, 0, sh) {
                pictures.push(p);
            }
            let mut clip = s;
            clip.h = sh;
            clip.cells.truncate((clip.w * clip.h) as usize);
            clip.regions.clear();
            screen.blit(&clip, 0, py + 1, 0);
            for mut x in f {
                x.y += py + 1;
                focusables.push(x);
            }
            for mut x in a {
                x.y += py + 1;
                askables.push(x);
            }
            py += sh + 1;
        }
        if let Some(text) = status_line {
            let c = screen.fgc(Tok::FgMuted, None);
            let shown: String = text.chars().take((w - 2 * mx) as usize).collect();
            screen.put(mx, h - 2, &shown, c, Bg::Keep, Attrs::NONE);
        }
        // what a ⌥-click would ask about: its cells tinted
        if let Some(hv) = &self.hover {
            for yy in hv.y.max(0)..(hv.y + hv.h).min(view_h) {
                for xx in hv.x.max(0)..(hv.x + hv.w).min(w) {
                    let under = screen.bg_at(xx, yy);
                    let tint = screen.bgc(Tok::AccentTint, under);
                    if let Some(i) = (yy * w + xx).try_into().ok().filter(|i: &usize| *i < screen.cells.len()) {
                        let cell = &mut screen.cells[i];
                        match tint {
                            Some(t) => {
                                cell.bg = Some(t);
                                cell.pix = false;
                            }
                            None => cell.attrs = cell.attrs.with(Attrs::REVERSE),
                        }
                    }
                }
            }
        }
        // the key bar
        if let Some(hv) = self.hover.clone() {
            let panel = screen.bgc(Tok::Panel, None);
            screen.put(0, h - 1, &" ".repeat(w as usize), None, Bg::Set(panel), Attrs::NONE);
            let bx = 1 + widgets::badge(&mut screen, 1, h - 1, "⌥ click", Tone::Accent, "?", None) + 1;
            let c = screen.fgc(Tok::FgSubtle, panel);
            let text: String = format!("asks about {}", hv.label).chars().take((w - bx - 1).max(0) as usize).collect();
            screen.put(bx, h - 1, &text, c, Bg::Keep, Attrs::NONE);
        } else if self.ask_mode {
            let panel = screen.bgc(Tok::Panel, None);
            screen.put(0, h - 1, &" ".repeat(w as usize), None, Bg::Set(panel), Attrs::NONE);
            let bx = 1 + widgets::badge(&mut screen, 1, h - 1, "Ask mode", Tone::Accent, "?", None) + 1;
            let c = screen.fgc(Tok::FgSubtle, panel);
            screen.put(bx, h - 1, "click what you want to ask about", c, Bg::Keep, Attrs::NONE);
            let fg = screen.fgc(Tok::Fg, None);
            let kb = if self.look.depth == Depth::Ansi16 {
                Some(horizon_tui::Color::Ansi(8))
            } else {
                screen.tok(Tok::KeyTop, panel)
            };
            screen.put(w - 16, h - 1, " Esc ", fg, Bg::Set(kb), Attrs::NONE);
            let c = screen.fgc(Tok::FgSubtle, panel);
            screen.put(w - 10, h - 1, "leave", c, Bg::Keep, Attrs::NONE);
        } else {
            let (left, right) = self.keys();
            let right: Vec<(&str, &str)> = right.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
            let left: Vec<(&str, &str)> = left.iter().map(|(a, b)| (*a, b.as_str())).collect();
            widgets::keybar(&mut screen, h - 1, &left, &right);
        }
        // the ask field over everything
        if let Some(a) = &self.ask {
            let t = &a.target;
            let bw = (w - 2).clamp(20, 64.max(t.w + 2).min(w - 2));
            let bx = (t.x - 1).clamp(0, (w - bw).max(0));
            let below = t.y + t.h + i32::from(t.h == 1);
            let by = if below + 3 < h { below } else { (t.y - 3).max(0) };
            let caret = width(&a.text.chars().take(a.caret).collect::<String>());
            widgets::ask_box(&mut screen, bx, by, bw, &t.label, &a.text, Some(caret), "ask");
        }
        self.focusables = focusables;
        self.askables = askables;
        self.pictures = pictures;
        screen
    }
}

/// Whether a Question has Tell me more's own text (`moreText`).
fn has_more_text(el: &El) -> bool {
    el.props.contains_key("moreText") || el.binding("moreText").is_some()
}

/// Whether a Question's value holds `id`.
fn is_picked(el: &El, id: &str) -> bool {
    el.props.get("value").and_then(Value::as_array).is_some_and(|v| v.iter().any(|x| x == id))
}

/// Text safe inside an OSC sequence.
fn clean(s: &str) -> String {
    s.chars().filter(|c| !c.is_control() && *c != ';').collect()
}
