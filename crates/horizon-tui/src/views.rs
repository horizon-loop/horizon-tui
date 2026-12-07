//! The views: catalog component name → a drawing over resolved props. A front end (A2UI today, OpenUI Lang later)
//! turns its tree into [`El`]s; the views draw them, register what can take focus, and lay out Rows and Columns at
//! cell size. Nothing here knows the protocol.

use std::collections::HashMap;

use serde_json::{Map, Value};

use crate::markdown::{Mark, markdown};
use crate::screen::{Attrs, Bg, Screen, width};
use crate::text::wrap_plain;
use crate::theme::Tok;
use crate::widgets::*;

/// One element to draw: its catalog name, resolved props, and child elements by slot.
#[derive(Clone, Debug, Default)]
pub struct El {
    /// Unique in its surface (the instance key).
    pub key: String,
    /// The component id as the front end names it.
    pub id: String,
    pub name: String,
    pub props: Map<String, Value>,
    pub slots: Vec<(String, Vec<El>)>,
    /// Data paths props are bound to (`value` → `/a/pick`), absolute.
    pub bindings: Map<String, Value>,
    /// Props that hold an action.
    pub actions: Vec<String>,
}

impl El {
    pub fn str(&self, key: &str) -> &str {
        self.props.get(key).and_then(Value::as_str).unwrap_or_default()
    }

    pub fn flag(&self, key: &str) -> bool {
        self.props.get(key).and_then(Value::as_bool).unwrap_or(false)
    }

    pub fn num(&self, key: &str) -> Option<f64> {
        self.props.get(key).and_then(Value::as_f64)
    }

    pub fn slot(&self, key: &str) -> &[El] {
        self.slots.iter().find(|(k, _)| k == key).map_or(&[], |(_, v)| v.as_slice())
    }

    pub fn children(&self) -> impl Iterator<Item = &El> {
        self.slots.iter().flat_map(|(_, v)| v)
    }

    pub fn binding(&self, key: &str) -> Option<&str> {
        self.bindings.get(key).and_then(Value::as_str)
    }

    pub fn has_action(&self, key: &str) -> bool {
        self.actions.iter().any(|a| a == key)
    }

    /// The text an element shows first: a label, a title, or its first child's.
    pub fn label(&self) -> String {
        for key in ["label", "title", "text", "source", "placeholder"] {
            let t = self.str(key);
            if !t.is_empty() {
                return t.to_owned();
            }
        }
        self.children().map(El::label).find(|l| !l.is_empty()).unwrap_or_default()
    }
}

/// Where the focus can go.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FocusId {
    pub surface: String,
    pub key: String,
}

/// What a focusable element does with keys.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Button,
    /// Segments, by value.
    Segmented(Vec<String>),
    /// A Question's parts: option ids, then "other", "more", "key".
    Question(Vec<String>),
    Field {
        multiline: bool,
    },
    Drop,
    Tag,
    Copy,
    Mark(String),
    CheckBox,
    /// A folded card's Show key.
    Show,
}

/// A focusable element, as the last frame drew it.
#[derive(Clone, Debug)]
pub struct Focusable {
    pub id: FocusId,
    pub el: El,
    pub kind: Kind,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// Something a point-and-ask can land on (every element drawn, innermost last).
#[derive(Clone, Debug)]
pub struct Askable {
    pub surface: String,
    pub el: El,
    /// The option or segment value under the pointer.
    pub value: Option<String>,
    pub label: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// View state that lives between frames, per focusable element.
#[derive(Clone, Debug, Default)]
pub struct ViewState {
    /// The segment, option part or mark under the inner cursor.
    pub cursor: usize,
    /// A Question's open option.
    pub open: Option<String>,
    /// A text field's caret, in chars.
    pub caret: usize,
    pub editing: bool,
    /// A text area's first shown row.
    pub top: i32,
    /// Files pasted into a text area, sent with the surface's next action.
    pub files: Vec<String>,
}

/// An ask marker on an element: (surface, component id, value) → state.
pub type AskKey = (String, String, Option<String>);

/// Per-frame drawing context.
pub struct Cx<'a> {
    pub surface: String,
    pub focus: Option<&'a FocusId>,
    pub states: &'a HashMap<FocusId, ViewState>,
    pub asks: &'a HashMap<AskKey, AskState>,
    /// Marks per component id of this surface.
    pub marks: &'a HashMap<String, Vec<Mark>>,
    /// Draw without input: nothing registers focus.
    pub read_only: bool,
    pub focusables: Vec<Focusable>,
    pub askables: Vec<Askable>,
    /// Ask markers to draw after the content: (x, y, state).
    pub markers: Vec<(i32, i32, AskState)>,
    in_card: bool,
}

impl<'a> Cx<'a> {
    pub fn new(
        surface: &str,
        focus: Option<&'a FocusId>,
        states: &'a HashMap<FocusId, ViewState>,
        asks: &'a HashMap<AskKey, AskState>,
        marks: &'a HashMap<String, Vec<Mark>>,
        read_only: bool,
    ) -> Cx<'a> {
        Cx {
            surface: surface.to_owned(),
            focus,
            states,
            asks,
            marks,
            read_only,
            focusables: Vec::new(),
            askables: Vec::new(),
            markers: Vec::new(),
            in_card: false,
        }
    }

    fn id(&self, el: &El) -> FocusId {
        FocusId { surface: self.surface.clone(), key: el.key.clone() }
    }

    fn focused(&self, el: &El) -> bool {
        self.focus.is_some_and(|f| f.surface == self.surface && f.key == el.key)
    }

    fn state(&self, el: &El) -> ViewState {
        self.states.get(&self.id(el)).cloned().unwrap_or_default()
    }

    fn focusable(&mut self, el: &El, kind: Kind, x: i32, y: i32, w: i32, h: i32) {
        if !self.read_only {
            self.focusables.push(Focusable { id: self.id(el), el: el.clone(), kind, x, y, w, h });
        }
    }

    fn askable(&mut self, el: &El, value: Option<&str>, label: String, x: i32, y: i32, w: i32, h: i32) {
        self.askables.push(Askable {
            surface: self.surface.clone(),
            el: el.clone(),
            value: value.map(str::to_owned),
            label,
            x,
            y,
            w,
            h,
        });
    }

    fn ask(&self, el: &El, value: Option<&str>) -> Option<AskState> {
        self.asks.get(&(self.surface.clone(), el.id.clone(), value.map(str::to_owned))).copied()
    }

    /// A scratch context for measuring: same state, registers nothing that stays.
    fn scratch(&self) -> Cx<'a> {
        Cx { in_card: self.in_card, ..Cx::new(&self.surface, self.focus, self.states, self.asks, self.marks, true) }
    }
}

/// The glyph to draw for a HorizonUI icon name: under Nerd Font, the Material Design icon for names whose Unicode
/// stand-in is shared or loose (the rest map through `widgets::nf` where they are drawn).
fn icon_in(nerd: bool, name: &str) -> &'static str {
    match name {
        "GitCommit" if nerd => COMMIT.0,
        "Error" if nerd => "\u{F05D6}",
        "Upload" if nerd => "\u{F0552}",
        _ => icon(name),
    }
}

/// A glyph for a HorizonUI icon name (one cell); empty when there is none.
pub fn icon(name: &str) -> &'static str {
    match name {
        "Check" => "✓",
        "Clock" => "◶",
        "Ban" => "⊘",
        "Error" | "Close" | "X" => "✕",
        "Edit" | "Pencil" | "PenLine" => "✎",
        "Play" => "▶",
        "Send" | "ArrowRight" => "➜",
        "Globe" => "⊕",
        "ArrowUp" | "Upload" => "↑",
        "ArrowDown" => "↓",
        "Warning" | "AlertTriangle" => "⚠",
        "Info" => "ℹ",
        "Image" => "⊡",
        "File" | "FileText" | "GitCommit" => "⌸",
        "Copy" => "◫",
        "Chat" | "MessageCircle" => "⋯",
        "Plus" => "+",
        "Search" => "⌕",
        "Star" | "Sparkle" | "Sparkles" => "✶",
        "Trash" => "⌫",
        "Link" => "↗",
        _ => "",
    }
}

fn variant(name: &str) -> KeyVariant {
    match name {
        "primary" => KeyVariant::Primary,
        "accent" | "ai" => KeyVariant::Accent,
        "ghost" | "borderless" => KeyVariant::Ghost,
        "danger" => KeyVariant::Danger,
        _ => KeyVariant::Secondary,
    }
}

/// Rows between children: a gap of 3 or more (12 px on the web) is one row.
fn gap_rows(el: &El) -> i32 {
    i32::from(el.num("gap").unwrap_or(0.0) >= 3.0)
}

/// Whether an element's top or bottom row holds pills that take a focus ring (they need a free row around them).
fn has_pills(el: &El) -> bool {
    match el.name.as_str() {
        "Button" | "SegmentedControl" => true,
        "Tag" => el.has_action("onRemove"),
        "Row" | "List" => el.children().any(has_pills),
        _ => false,
    }
}

/// The columns a text child wants on one line (its source without Markdown marks).
fn text_width(el: &El) -> i32 {
    let t = match el.name.as_str() {
        "Markdown" => el.str("source"),
        "Text" => el.str("text"),
        _ => return 0,
    };
    width(&t.replace("**", "").replace('`', "  "))
}

/// The columns an element takes when it doesn't stretch; `None` for text and containers that fill.
fn natural(el: &El) -> Option<i32> {
    match el.name.as_str() {
        "Button" => {
            let ic = icon(el.str("leading"));
            Some(width(&el.label()) + if ic.is_empty() { 0 } else { 2 } + 4)
        }
        "Badge" => {
            let ic = icon(el.str("icon"));
            Some(width(el.str("label")) + if ic.is_empty() { 0 } else { 2 } + 2)
        }
        "Tag" => {
            let ic = icon(el.str("icon"));
            Some(
                width(el.str("label"))
                    + if ic.is_empty() { 0 } else { 2 }
                    + if el.has_action("onRemove") { 3 } else { 0 }
                    + 2,
            )
        }
        "SegmentedControl" => {
            let opts = seg_options(el);
            Some(segmented_width(&opts.iter().map(|(_, l, i)| (l.as_str(), icon(i))).collect::<Vec<_>>()))
        }
        "Icon" => Some(1),
        "Text" if el.num("weight").is_none() => Some(width(el.str("text"))),
        _ => None,
    }
}

/// The columns an element's ask markers take after it in a row (each marker plus a space): its own, and for a
/// segmented control one per asked segment.
fn markers_width(cx: &Cx, el: &El) -> i32 {
    let one = |st: Option<AskState>| st.map_or(0, |st| ask_mark_width(st) + 1);
    let mut w = one(cx.ask(el, None));
    if el.name == "SegmentedControl" {
        w += seg_options(el).iter().map(|(v, _, _)| one(cx.ask(el, Some(v)))).sum::<i32>();
    }
    w
}

/// [`natural`] with the element's ask markers: what it takes in a row.
fn natural_in(cx: &Cx, el: &El) -> Option<i32> {
    natural(el).map(|n| n + markers_width(cx, el))
}

/// A segmented control's options: value, label and icon name.
fn seg_options(el: &El) -> Vec<(String, String, String)> {
    el.props
        .get("options")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|o| {
                    let s = |k: &str| o.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
                    (s("value"), s("label"), s("icon"))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Draws `el` at (x, y) in `w` columns; returns the rows it took.
pub fn draw(cx: &mut Cx, s: &mut Screen, el: &El, x: i32, y: i32, w: i32) -> i32 {
    let at = cx.askables.len();
    let h = match el.name.as_str() {
        "Column" => column(cx, s, el.slot("children"), gap_rows(el), x, y, w),
        "List" if el.str("direction") == "horizontal" => row(cx, s, el, x, y, w),
        "List" => column(cx, s, el.slot("children"), 0, x, y, w),
        "Row" => row(cx, s, el, x, y, w),
        "Card" => card_view(cx, s, el, x, y, w),
        // an asked text keeps its marker's room at its right end
        "Text" => text_view(s, el, x, y, w - markers_width(cx, el)),
        "Markdown" => markdown_view(cx, s, el, x, y, w - markers_width(cx, el)),
        "Button" => button(cx, s, el, x, y),
        "SegmentedControl" => seg_view(cx, s, el, x, y),
        "Question" => question_view(cx, s, el, x, y, w),
        "TextField" | "TextArea" => field_view(cx, s, el, x, y, w),
        "CodeBlock" => code_view(cx, s, el, x, y, w),
        "Tag" => tag_view(cx, s, el, x, y),
        "Badge" => {
            let ic = icon_in(s.nerd, el.str("icon"));
            badge(s, x, y, el.str("label"), tone_of(el.str("tone")), ic, None);
            1
        }
        "InlineAlert" => {
            let t = el.str("tone");
            let ic = match el.str("icon") {
                "" => match t {
                    "success" => "✓",
                    "info" | "accent" | "neutral" => "ℹ",
                    _ => "⚠",
                },
                name => icon_in(s.nerd, name),
            };
            inline_alert(s, x, y, w, tone_of(t), el.str("title"), el.str("text"), ic)
        }
        "Divider" => {
            let ch = if el.str("variant") == "dashed" { "┄" } else { "─" };
            hline(s, x, y, w, Tok::LineSoft, ch);
            let label = el.str("label");
            if !label.is_empty() {
                let c = s.fgc(Tok::FgSubtle, None);
                s.put(x + 2, y, &format!(" {label} "), c, Bg::Keep, Attrs::NONE);
            }
            1
        }
        "FileDrop" => {
            let focused = cx.focused(el);
            let h = file_drop(s, x, y, w, el.str("title"), el.str("hint"), focused, None);
            cx.focusable(el, Kind::Drop, x, y, w, h);
            h
        }
        "Image" => {
            let url = el.str("url");
            let name = url.rsplit('/').next().unwrap_or(url);
            let detail = el.str("description");
            tag(s, x, y, if name.is_empty() { "image" } else { name }, "⊡", false, None, false, detail);
            1
        }
        "Icon" => {
            let c = s.fgc(Tok::FgMuted, None);
            let name = el.props.get("name").and_then(Value::as_str).unwrap_or_default();
            let ic = nf(s, icon_in(s.nerd, name));
            s.put(x, y, ic, c, Bg::Keep, Attrs::NONE);
            1
        }
        "CheckBox" => {
            let on = el.flag("value");
            let focused = cx.focused(el);
            let c = s.fgc(if focused { Tok::FocusRing } else { Tok::Fg }, None);
            let ic = nf(s, if on { "☑" } else { "☐" });
            s.put(x, y, ic, c, Bg::Keep, Attrs::NONE);
            let c = s.fgc(Tok::Fg, None);
            let lw = s.put(x + 2, y, el.str("label"), c, Bg::Keep, Attrs::NONE);
            cx.focusable(el, Kind::CheckBox, x, y, lw + 2, 1);
            1
        }
        other => {
            badge(s, x, y, &format!("Unsupported: {other}"), Tone::Neutral, "", None);
            1
        }
    };
    // the element before what it holds, so the innermost target is the last one under a point
    let label = ask_label(el);
    cx.askable(el, None, label, x, y, w, h.max(1));
    let me = cx.askables.pop().expect("just pushed");
    cx.askables.insert(at, me);
    let mut h = h;
    if matches!(el.name.as_str(), "Button" | "Tag" | "Badge" | "SegmentedControl") {
        // a pill's markers (its own, then one per asked segment) follow it in the room its row gave it; without
        // that room they go on their own line under it, past the focus ring's row
        let mut states: Vec<AskState> = cx.ask(el, None).into_iter().collect();
        if el.name == "SegmentedControl" {
            states.extend(seg_options(el).iter().filter_map(|(v, _, _)| cx.ask(el, Some(v))));
        }
        if !states.is_empty() {
            let n = natural(el).unwrap_or(0);
            let (mut mx, my) = if n + markers_width(cx, el) <= w { (x + n + 1, y) } else { (x, y + 2) };
            for st in states {
                cx.markers.push((mx, my, st));
                mx += ask_mark_width(st) + 1;
            }
            h = h.max(my - y + 1);
        }
    } else if let Some(state) = cx.ask(el, None)
        && !matches!(el.name.as_str(), "Column" | "Row" | "List")
    {
        let mw = ask_mark_width(state);
        let (mx, my) = match el.name.as_str() {
            // in the room the text left free
            "Text" | "Markdown" => (x + w - mw, y),
            // on the top border, clear of the corner
            _ => (x + w - mw - 2, y),
        };
        cx.markers.push((mx, my, state));
    }
    h
}

/// What an ask about an element is labelled, as bluedoc's web feed names it.
pub fn ask_label(el: &El) -> String {
    let kind = match el.name.as_str() {
        "Button" => "Button",
        "Question" => "Question",
        "TextField" | "TextArea" => "Field",
        "CodeBlock" => "Code",
        "Markdown" | "Text" => "Text",
        "SegmentedControl" => "Choice",
        "FileDrop" => "Drop",
        other => other,
    };
    let mut label = el.label();
    if label.chars().count() > 48 {
        label = label.chars().take(47).collect::<String>() + "…";
    }
    if label.is_empty() { kind.to_owned() } else { format!("{kind}: {label}") }
}

fn column(cx: &mut Cx, s: &mut Screen, kids: &[El], gap: i32, x: i32, y: i32, w: i32) -> i32 {
    let mut cy = y;
    let mut prev: Option<&El> = None;
    for kid in kids {
        // a Divider is the space between the blocks either side of it: one row before it, none after (a focus
        // ring above the next block may sit on the hairline)
        if let Some(p) = prev.filter(|p| p.name != "Divider") {
            let ring = i32::from(has_pills(p) || has_pills(kid));
            cy += gap.max(ring);
        }
        cy += draw(cx, s, kid, x, cy, w);
        prev = Some(kid);
    }
    cy - y
}

fn row(cx: &mut Cx, s: &mut Screen, el: &El, x: i32, y: i32, w: i32) -> i32 {
    let kids = el.slot("children");
    if kids.is_empty() {
        return 0;
    }
    let gaps = gaps(kids);
    let nat: Vec<Option<i32>> = kids.iter().map(|k| natural_in(cx, k)).collect();
    let fixed: i32 = nat.iter().flatten().sum::<i32>() + gaps.iter().sum::<i32>();
    let flex = nat.iter().filter(|n| n.is_none()).count() as i32;
    let free = w - fixed;
    // Pills only (chips, keys) that don't fit wrap onto more lines, as a row does on the web.
    if flex == 0 && free < 0 {
        return flow(cx, s, kids, &nat, &gaps, x, y, w);
    }
    // A text beside fixed children stacks above them when its share would wrap it narrower than it needs: under
    // 28 columns and under its own length (a step's text beside its segments in a narrow pane).
    let share = if flex > 0 { free / flex } else { 0 };
    let cramped = kids.iter().zip(&nat).any(|(k, n)| n.is_none() && share < 28 && share < text_width(k));
    if free < 0 || (flex > 0 && (share < 16 || cramped)) {
        return column(cx, s, kids, 1, x, y, w);
    }
    let start = match el.str("justify") {
        "end" if flex == 0 => x + free,
        "center" if flex == 0 => x + free / 2,
        _ => x,
    };
    let between = if el.str("justify") == "spaceBetween" && flex == 0 && kids.len() > 1 {
        free / (kids.len() as i32 - 1)
    } else {
        0
    };
    let mut cx_ = start;
    let mut h = 1;
    for (i, (kid, n)) in kids.iter().zip(&nat).enumerate() {
        let kw = n.unwrap_or(free / flex.max(1));
        let kh = draw(cx, s, kid, cx_, y, kw);
        h = h.max(kh);
        cx_ += kw + gaps.get(i).copied().unwrap_or(0) + between;
    }
    h
}

/// The columns between neighbours in a row, as the boards space them (f1, f3, f5): one, and two between two
/// filled keys (room for a focus ring's arc beside a cap).
fn gaps(kids: &[El]) -> Vec<i32> {
    let filled_key = |k: &El| k.name == "Button" && k.str("variant") != "ghost";
    kids.windows(2).map(|p| if filled_key(&p[0]) && filled_key(&p[1]) { 2 } else { 1 }).collect()
}

/// Fixed-width children left to right, on as many lines as they need; a free row between lines when they hold
/// focusable pills (their rings).
fn flow(cx: &mut Cx, s: &mut Screen, kids: &[El], nat: &[Option<i32>], gaps: &[i32], x: i32, y: i32, w: i32) -> i32 {
    let line_gap = i32::from(kids.iter().any(has_pills));
    let (mut cx_, mut cy) = (x, y);
    for (i, (kid, n)) in kids.iter().zip(nat).enumerate() {
        let kw = n.unwrap_or(w);
        if cx_ > x && cx_ + kw > x + w {
            cx_ = x;
            cy += 1 + line_gap;
        }
        draw(cx, s, kid, cx_, cy, kw);
        cx_ += kw + gaps.get(i).copied().unwrap_or(0);
    }
    cy - y + 1
}

fn card_view(cx: &mut Cx, s: &mut Screen, el: &El, x: i32, y: i32, w: i32) -> i32 {
    let actions = el.slot("actions").to_vec();
    let footer = el.slot("footer").to_vec();
    let child = el.slot("child").to_vec();
    let title = el.str("title").to_owned();
    let desc = el.str("description").to_owned();
    let was = cx.in_card;
    cx.in_card = true;
    let body = |cx: &mut Cx, t: &mut Screen, ix: i32, mut y: i32, iw: i32| {
        if !title.is_empty() || !desc.is_empty() {
            let badge_el = actions.first().cloned();
            let bw = badge_el.as_ref().map_or(0, |b| natural(b).unwrap_or(10));
            let right = |t: &mut Screen, edge: i32, by: i32| {
                if let Some(b) = &badge_el {
                    draw(&mut cx.scratch(), t, b, edge - bw, by, bw);
                }
            };
            let rb: Option<(RightBadge, i32)> = badge_el.as_ref().map(|_| (&right as RightBadge, bw));
            y += card_head(t, ix, y, iw, &title, &desc, rb);
            y += 1;
        }
        for c in &child {
            y += draw(cx, t, c, ix, y, iw);
        }
        if !footer.is_empty() {
            y += 1;
            // the footer's hairline runs the card's width, inside its edges
            hline(t, ix - 2, y, iw + 4, Tok::LineSoft, "─");
            y += 2;
            for f in &footer {
                y += draw(cx, t, f, ix, y, iw);
            }
        }
        y
    };
    // measure on scratch, then draw
    let mut scratch = s.scratch(s.w, 400);
    let mut m = cx.scratch();
    // the last row holding keys: a row for their focus ring before the padding
    let ring = i32::from(footer.last().or(child.last()).is_some_and(has_pills));
    let h = body(&mut m, &mut scratch, x + 3, 2, w - 6) - 2 + ring;
    card_frame(s, x, y, w, h + 2, None);
    body(cx, s, x + 3, y + 2, w - 6);
    cx.in_card = was;
    h + 4
}

fn text_view(s: &mut Screen, el: &El, x: i32, y: i32, w: i32) -> i32 {
    let (tok, bold) = match el.str("variant") {
        "caption" => (Tok::FgSubtle, false),
        "heading" | "h1" | "h2" | "h3" | "h4" | "h5" => (Tok::Fg, true),
        _ => (Tok::Fg, false),
    };
    md(s, x, y, w, el.str("text"), tok, bold, false)
}

fn markdown_view(cx: &mut Cx, s: &mut Screen, el: &El, x: i32, y: i32, w: i32) -> i32 {
    let marks = cx.marks.get(&el.id).cloned().unwrap_or_default();
    let focus = cx.focused(el).then(|| cx.state(el).cursor);
    let drawn = markdown(s, x, y, w, el.str("source"), Tok::Fg, &marks, focus);
    if !marks.is_empty() {
        let first = drawn.marks.first().copied();
        if let Some((_, mx, my, mw)) = first {
            cx.focusable(el, Kind::Mark(String::new()), mx, my, mw, 1);
        }
    }
    drawn.rows
}

fn button(cx: &mut Cx, s: &mut Screen, el: &El, x: i32, y: i32) -> i32 {
    let state = if el.flag("disabled") || el.flag("loading") {
        KeyState::Disabled
    } else if cx.focused(el) {
        KeyState::Focused
    } else {
        KeyState::Default
    };
    let ic = icon_in(s.nerd, el.str("leading"));
    let w = key(s, x, y, &el.label(), variant(el.str("variant")), state, ic, None);
    if state != KeyState::Disabled && el.has_action("action") {
        cx.focusable(el, Kind::Button, x, y, w, 1);
    }
    1
}

fn seg_view(cx: &mut Cx, s: &mut Screen, el: &El, x: i32, y: i32) -> i32 {
    let opts = seg_options(el);
    let value = el.str("value");
    let selected = opts.iter().position(|(v, _, _)| v == value);
    let focused = cx.focused(el).then(|| cx.state(el).cursor.min(opts.len().saturating_sub(1)));
    // each icon in the pane's set: under Nerd Font a name may have its own glyph (Error: alert-circle)
    let pairs: Vec<(&str, &str)> = opts.iter().map(|(_, l, i)| (l.as_str(), icon_in(s.nerd, i))).collect();
    let w = segmented(s, x, y, &pairs, selected, focused, None, el.flag("disabled"));
    if !el.flag("disabled") {
        cx.focusable(el, Kind::Segmented(opts.iter().map(|(v, _, _)| v.clone()).collect()), x, y, w, 1);
    }
    // each segment is its own ask target, with its value
    let mut sx = x + 2;
    for (v, l, i) in &opts {
        let sw = width(l) + if i.is_empty() { 0 } else { 2 } + 2;
        cx.askable(el, Some(v), format!("Option: {l}"), sx, y, sw, 1);
        sx += sw + 1;
    }
    1
}

fn question_view(cx: &mut Cx, s: &mut Screen, el: &El, x: i32, y: i32, w: i32) -> i32 {
    let st = cx.state(el);
    // asked options, by id: their rows keep room for the marker
    let cx_asks: HashMap<String, AskState> = cx
        .asks
        .iter()
        .filter(|((sf, c, v), _)| *sf == cx.surface && *c == el.id && v.is_some())
        .map(|((_, _, v), st)| (v.clone().unwrap_or_default(), *st))
        .collect();
    let focused = cx.focused(el);
    let options: Vec<QOption> = el
        .props
        .get("options")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|o| {
                    let s = |k: &str| o.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
                    let list = |k: &str| {
                        o.get(k)
                            .and_then(Value::as_array)
                            .map(|v| v.iter().filter_map(|t| t.as_str().map(str::to_owned)).collect())
                            .unwrap_or_default()
                    };
                    let effort = match (s("effort").as_str(), s("detail")) {
                        ("", d) => d,
                        (e, d) => {
                            let e = format!("{}{} effort", e[..1].to_uppercase(), &e[1..]);
                            if d.is_empty() { e } else { format!("{e} · {d}") }
                        }
                    };
                    let reserve = cx_asks.get(&s("id")).map_or(0, |st| ask_mark_width(*st) + 1);
                    QOption {
                        reserve,
                        id: s("id"),
                        label: s("label"),
                        recommended: o.get("recommended").and_then(Value::as_bool).unwrap_or(false),
                        description: s("description"),
                        pros: list("pros"),
                        cons: list("cons"),
                        effort,
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    let value: Vec<String> = match el.props.get("value") {
        Some(Value::Array(a)) => a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect(),
        Some(Value::String(v)) if !v.is_empty() => vec![v.clone()],
        _ => Vec::new(),
    };
    let allow_other = el.props.get("allowOther").and_then(Value::as_bool).unwrap_or(true);
    let allow_more = el.props.get("allowMore").and_then(Value::as_bool).unwrap_or(true);
    let mut parts: Vec<String> = options.iter().map(|o| o.id.clone()).collect();
    if allow_other {
        parts.push("other".into());
    }
    // Tell me more's own field (moreText), open while Tell me more is the pick
    let more_text =
        (el.props.contains_key("moreText") || el.binding("moreText").is_some()).then(|| el.str("moreText").to_owned());
    let more_picked = value.iter().any(|v| v == "more");
    let more_open = allow_more && more_text.is_some() && more_picked;
    if allow_more {
        parts.push("more".into());
        if more_open {
            parts.push("moretext".into());
        }
    }
    let answered = el.str("status") == "answered";
    let sending = el.str("status") == "sending";
    let has_key = el.has_action("onSubmit") && !answered;
    if has_key {
        parts.push("key".into());
    }
    let focus_part = focused.then(|| parts.get(st.cursor.min(parts.len().saturating_sub(1))).cloned()).flatten();
    // the status line as HorizonUI's Question words it
    let count = value.iter().filter(|v| v.as_str() != "more").count();
    let status_line = if answered {
        "Answered".to_owned()
    } else if sending {
        "Sending…".to_owned()
    } else if value.iter().any(|v| v == "more") {
        "Tell me more · not sent yet".to_owned()
    } else if count == 0 {
        "Nothing picked yet".to_owned()
    } else if el.flag("multiple") {
        format!("{count} picked")
    } else {
        format!("{count} picked · not sent yet")
    };
    let q = QuestionView {
        rich: s.rich,
        title: el.str("title").to_owned(),
        description: el.str("description").to_owned(),
        options,
        value,
        focus: focus_part,
        open: st.open.clone(),
        allow_other,
        allow_more,
        other_text: el.str("otherText").to_owned(),
        more_text,
        more_placeholder: match el.str("morePlaceholder") {
            "" => "What should the agent explain?".to_owned(),
            p => p.to_owned(),
        },
        multiple: el.flag("multiple"),
        status_line,
        // the send key: Question's submitLabel, Send answer without one, and Ask while Tell me more (with its
        // field) is the pick, whatever submitLabel says
        key_label: submit_label(el, more_open),
        show_key: has_key,
    };
    let thread: Vec<(String, String, bool)> = el
        .props
        .get("thread")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|m| {
                    let s = |k: &str| m.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
                    (s("author"), s("text"), m.get("agent").and_then(Value::as_bool).unwrap_or(false))
                })
                .collect()
        })
        .unwrap_or_default();
    let framed_ = !cx.in_card;
    let (qx, qy, qw) = if framed_ { (x + 3, y + 2, w - 6) } else { (x, y, w) };
    let qh = q.height(qw);
    let mut th = 0;
    for (author, text, _) in &thread {
        th += wrap_plain(text, qw - width(author) - 4).len() as i32;
    }
    // the send key on the last row: a row for its focus ring before the card's padding
    let body_h = qh + if thread.is_empty() { i32::from(q.show_key) } else { th + 1 };
    if framed_ {
        card_frame(s, x, y, w, body_h + 2, None);
    }
    question(s, qx, qy, qw, &q);
    // the parts' rows for focus and asks: options are regions named option-<id>
    let mut ty = qy + qh + 1;
    for (author, text, agent) in &thread {
        let c = s.fgc(if *agent { Tok::AccentFg } else { Tok::Fg }, None);
        let aw = s.put(qx + 1, ty, author, c, Bg::Keep, Attrs::BOLD);
        for line in wrap_plain(text, qw - aw - 4) {
            let c = s.fgc(Tok::FgMuted, None);
            s.put(qx + aw + 3, ty, &line, c, Bg::Keep, Attrs::NONE);
            ty += 1;
        }
    }
    if !answered && !el.flag("disabled") {
        cx.focusable(el, Kind::Question(parts.clone()), qx, qy, qw, qh);
    }
    for (part, region) in [("other", "other"), ("more", "tell-me-more"), ("moretext", "more-field"), ("key", "answer")]
    {
        if let Some(r) = s.region_of(region).cloned() {
            cx.askable(el, Some(part), ask_label(el), r.x, r.y, r.w, r.h);
        }
    }
    for o in &q.options {
        if let Some(r) = s.region_of(&format!("option-{}", o.id)).cloned() {
            cx.askable(el, Some(&o.id), format!("Option: {}", o.label), r.x, r.y, r.w, 1);
            if let Some(stt) = cx.ask(el, Some(&o.id)) {
                // in the room the row kept free: before ▾, or before "Your pick" on the open pick
                let picked_open = q.open.as_deref() == Some(o.id.as_str()) && q.value.contains(&o.id);
                let right = r.x + r.w - 3 - if picked_open { 11 } else { 0 };
                cx.markers.push((right - o.reserve, r.y, stt));
            }
        }
    }
    if framed_ { body_h + 4 } else { body_h }
}

/// The label of a Question's send key: `submitLabel`, else Send answer; Ask while Tell me more is the pick.
pub fn submit_label(el: &El, more_open: bool) -> String {
    match (more_open, el.str("submitLabel")) {
        (true, _) => "Ask".into(),
        (false, "") => "Send answer".into(),
        (false, l) => l.to_owned(),
    }
}

fn field_view(cx: &mut Cx, s: &mut Screen, el: &El, x: i32, y: i32, w: i32) -> i32 {
    let multiline = el.name == "TextArea";
    let st = cx.state(el);
    let focused = cx.focused(el);
    let value = el.str("value").to_owned();
    let tw = w - 4;
    let lines = wrap_field(&value, tw);
    let rows = if multiline {
        let min = el.num("minRows").unwrap_or(1.0).max(1.0) as i32;
        let max = el.num("maxRows").unwrap_or(8.0).max(min as f64) as i32;
        (lines.len() as i32).clamp(min, max)
    } else {
        1
    };
    let editing = focused && st.editing;
    let caret = if editing { Some(caret_at(&lines, st.caret.min(value.chars().count()))) } else { None };
    let mut top = st.top;
    if let Some((r, _)) = caret {
        if r < top {
            top = r;
        } else if r >= top + rows {
            top = r - rows + 1;
        }
    }
    let label = el.str("label").to_owned();
    let f = FieldView {
        value: &value,
        placeholder: el.str("placeholder"),
        label: &label,
        focused,
        cursor: editing,
        rows,
        caret,
        top,
        // a TextField's label sits right above it: no room to grow
        rich_rows: 0.0,
    };
    let h = field(s, x, y, w, &f, None);
    let mut extra = 0;
    if !st.files.is_empty() {
        let mut fx = x + 1;
        for p in &st.files {
            let name = p.rsplit('/').next().unwrap_or(p);
            fx += tag(s, fx, y + h, name, "⊡", false, None, false, "") + 1;
        }
        extra = 1;
    }
    if !el.flag("disabled") {
        cx.focusable(el, Kind::Field { multiline }, x, y, w, h);
    }
    h + extra
}

fn code_view(cx: &mut Cx, s: &mut Screen, el: &El, x: i32, y: i32, w: i32) -> i32 {
    let lang = el.str("language");
    let label = match (el.str("label"), el.str("filename")) {
        ("", "") => "Code",
        ("", f) => f,
        (l, _) => l,
    };
    let lines: Vec<Vec<(String, CodeTok)>> = el.str("code").lines().map(|l| shell_tokens(l, lang)).collect();
    let focused = cx.focused(el);
    let h = code_block(s, x, y, w, label, lang, &lines, if focused { KeyState::Focused } else { KeyState::Default });
    cx.focusable(el, Kind::Copy, x + w - 8, y + 1, 6, 1);
    h
}

/// Splits a shell line into command, flags, strings and arguments for colouring; other languages stay plain.
fn shell_tokens(line: &str, lang: &str) -> Vec<(String, CodeTok)> {
    if lang != "bash" {
        return vec![(line.to_owned(), CodeTok::Plain)];
    }
    let mut out: Vec<(String, CodeTok)> = Vec::new();
    let mut first = true;
    for (i, word) in line.split(' ').enumerate() {
        let kind = if first && !word.is_empty() {
            first = false;
            CodeTok::Cmd
        } else if word.starts_with('-') {
            CodeTok::Flag
        } else if word.starts_with('"') || word.starts_with('\'') {
            CodeTok::Str
        } else {
            CodeTok::Arg
        };
        let text = if i == 0 { word.to_owned() } else { format!(" {word}") };
        match out.last_mut() {
            Some((t, k)) if *k == kind && kind == CodeTok::Arg => t.push_str(&text),
            _ if kind == CodeTok::Flag || kind == CodeTok::Str => {
                if let Some((t, CodeTok::Arg)) = out.last_mut() {
                    t.push(' ');
                } else if i > 0 {
                    out.push((" ".into(), CodeTok::Arg));
                }
                out.push((word.to_owned(), kind));
            }
            _ => out.push((text, kind)),
        }
    }
    out
}

fn tag_view(cx: &mut Cx, s: &mut Screen, el: &El, x: i32, y: i32) -> i32 {
    let remove = el.has_action("onRemove");
    let focused = cx.focused(el);
    let ic = icon_in(s.nerd, el.str("icon"));
    let w = tag(s, x, y, el.str("label"), ic, remove, None, focused, "");
    if remove {
        cx.focusable(el, Kind::Tag, x, y, w, 1);
    }
    1
}

/// Draws the ask markers a frame collected.
pub fn draw_markers(s: &mut Screen, markers: &[(i32, i32, AskState)]) {
    for &(x, y, st) in markers {
        ask_mark(s, x, y, st, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_lines_colour_command_flags_and_args() {
        let t = shell_tokens("gh pr create --reviewer sam", "bash");
        let kinds: Vec<CodeTok> = t.iter().map(|(_, k)| *k).collect();
        let text: String = t.iter().map(|(s, _)| s.as_str()).collect();
        assert_eq!(text, "gh pr create --reviewer sam");
        assert_eq!(kinds[0], CodeTok::Cmd);
        assert!(t.iter().any(|(s, k)| s == "--reviewer" && *k == CodeTok::Flag));
    }
}
