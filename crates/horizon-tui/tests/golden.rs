//! The approved design screens, drawn with the library and compared cell for cell with the design painter's grids
//! (`plans/horizon-tui-design.paint.py --cells`, copied to `tests/golden/`). When one differs, the approved design
//! wins unless a new design revision is approved.

use std::cell::Cell;
use std::path::Path;

use horizon_tui::widgets::*;
use horizon_tui::{Color, Depth, Scheme, Screen, Tok, color::TANGO, screen::Attrs, screen::Bg};
use serde_json::Value;

const STEP: [(&str, &str); 3] = [("Done", "✓"), ("Not yet", "◶"), ("Can't", "⊘")];
const CLAIM: [(&str, &str); 3] = [("Works", "✓"), ("Broken", "✕"), ("Tweak", "")];
const QUOTE: [(&str, &str); 5] = [("Explain", ""), ("Wrong", ""), ("Do this instead", ""), ("Yes", ""), ("No", "")];

thread_local! {
    /// Draw with Nerd Font icons (the goldens under `nerd/`).
    static NERD: Cell<bool> = const { Cell::new(false) };
}

/// Puts text, or an icon (one glyph) in the screen's icon set.
fn put(s: &mut Screen, x: i32, y: i32, t: &str, tok: Tok, attrs: Attrs) -> i32 {
    let c = s.fgc(tok, None);
    let t = nf(s, t);
    s.put(x, y, t, c, Bg::Keep, attrs)
}

fn pane(w: i32, h: i32, scheme: Scheme, depth: Depth, title: &str, counts: &str, agent: &str) -> (Screen, i32, i32) {
    let mut s = Screen::with_default_base(w, h, scheme, depth);
    s.nerd = NERD.get();
    header(&mut s, 0, 2, w - 4, title, counts, agent, true);
    (s, 2, w - 4)
}

fn opt(id: &str, label: &str, desc: &str) -> QOption {
    QOption { id: id.into(), label: label.into(), description: desc.into(), ..Default::default() }
}

fn retry(focus: &str) -> QuestionView {
    QuestionView {
        title: "Which retry policy should the charge client use?".into(),
        description: "Recommend backoff: the gateway rate-limits bursts of retries.".into(),
        kind: "options".into(),
        when: "9 min".into(),
        value: vec!["backoff".into()],
        open: Some("backoff".into()),
        focus: Some(focus.into()),
        options: vec![
            QOption {
                recommended: true,
                pros: vec![
                    "Stays under the gateway's 10-per-second limit".into(),
                    "Rides out the usual 1–2 s blips".into(),
                ],
                cons: vec!["Slowest failure: 3.5 s of spinner".into()],
                effort: "Low effort · 12 lines in `retry.ts`".into(),
                ..opt(
                    "backoff",
                    "Backoff, 3 tries",
                    "Waits 0.5 s, 1 s, then 2 s; a failed charge shows its error by 3.5 s.",
                )
            },
            opt("fixed", "Fixed 1 s, 5 tries", "Up to 5 s before the error shows; bursts hit the rate limit."),
            opt("none", "Fail fast, no retry", "The error shows at once; about 2% of charges fail on flaky networks."),
        ],
        ..Default::default()
    }
}

fn key_(s: &mut Screen, x: i32, y: i32, label: &str, v: KeyVariant, st: KeyState, icon: &str, name: &str) -> i32 {
    key(s, x, y, label, v, st, icon, Some(name))
}

fn new_badge(s: &mut Screen, x: i32, y: i32) {
    badge(s, x, y, "New", Tone::Accent, "", Some("new"));
}

fn steps(scheme: Scheme, depth: Depth) -> Screen {
    let (mut s, mx, cw) = pane(100, 30, scheme, depth, "payments-api", "2 open · 1 answered · 0 sent", "omp");
    let y = 2 + collapsed(
        &mut s,
        mx,
        2,
        cw,
        "Which retry policy should the charge client use?",
        "Backoff, 3 tries",
        "options",
        "9 min",
        "answered",
    );
    anchor(&mut s, mx, y, "Before I test it against the sandbox:");
    let body = |t: &mut Screen, ix: i32, mut y: i32, iw: i32| {
        y += card_head(
            t,
            ix,
            y,
            iw,
            "Set up the Payco sandbox",
            "omp tests the retry against it once both are done.",
            "steps",
            "9 min",
            CardStatus::New,
            Some(&new_badge),
        );
        y += 1;
        let seg_w = segmented_width(&STEP);
        segmented(t, ix + iw - seg_w, y, &STEP, Some(0), None, Some("step-1-pick"), false);
        y += md(t, ix, y, iw - seg_w - 2, "**1.** Put `PAYCO_SANDBOX_KEY` in `.env.local`", Tok::Fg, false, false) + 1;
        hline(t, ix, y, iw, Tok::LineSoft, "─");
        y += 1;
        segmented(t, ix + iw - seg_w, y, &STEP, None, None, Some("step-2-pick"), false);
        y += md(
            t,
            ix,
            y,
            iw - seg_w - 2,
            "**2.** Run `payco listen --forward localhost:4242/webhooks`",
            Tok::Fg,
            false,
            false,
        ) + 1;
        let f = FieldView {
            placeholder: "payco.test/wh/…",
            focused: true,
            label: "The forwarding address it prints",
            cursor: true,
            ..Default::default()
        };
        y += field(t, ix + 3, y, iw - 3, &f, Some("step-2-value"));
        y
    };
    framed(&mut s, mx, y + 1, cw, "card", &body);
    composer(&mut s, mx, 24, cw, "omp", "1 answer to send", false);
    keybar(
        &mut s,
        29,
        &[("Tab", "next"), ("⇧Tab", "back"), ("Enter", "keep"), ("Esc", "leave the field")],
        &[("q", "close")],
    );
    s
}

fn questions(scheme: Scheme, depth: Depth) -> Screen {
    let (mut s, mx, cw) = pane(100, 30, scheme, depth, "coupon-signout", "2 open · 1 answered · 0 sent", "Claude Code");
    anchor(&mut s, mx, 2, "Two things before I push:");
    let rec = |id: &str, label: &str| QOption { recommended: true, ..opt(id, label, "") };
    let q1 = QuestionView {
        title: "1. Keep which coupon when a guest cart merges in?".into(),
        kind: "questions".into(),
        when: "2 min".into(),
        description: "Recommend the higher discount: nobody loses a code they typed.".into(),
        value: vec!["higher".into()],
        options: vec![
            rec("higher", "The higher discount"),
            opt("signed", "The signed-in cart's", ""),
            opt("guest", "The guest cart's", ""),
        ],
        focus: Some("signed".into()),
        status_line: "Recommended pick · not answered yet".into(),
        ..Default::default()
    };
    let q2 = QuestionView {
        title: "2. An expired coupon: show a notice or drop it silently?".into(),
        kind: "questions".into(),
        when: "2 min".into(),
        description: "Recommend a notice: Mia asked for one in #1188.".into(),
        value: vec!["notice".into()],
        options: vec![rec("notice", "Show a notice"), opt("silent", "Drop it silently", "")],
        status_line: "Recommended pick · not answered yet".into(),
        ..Default::default()
    };
    let mut y = 3;
    y += framed(&mut s, mx, y, cw, "question-1", &|t, ix, yy, iw| yy + question(t, ix, yy, iw, &q1)) + 1;
    framed(&mut s, mx, y, cw, "question-2", &|t, ix, yy, iw| yy + question(t, ix, yy, iw, &q2));
    scrollbar(&mut s, 99, 2, 27, 0, 19);
    keybar(&mut s, 29, &[("↑↓", "option"), ("Space", "pick"), ("Tab", "next"), ("A", "accept all")], &[("q", "close")]);
    s
}

fn options(scheme: Scheme, depth: Depth) -> Screen {
    let (mut s, mx, cw) = pane(100, 30, scheme, depth, "payments-api", "2 open · 0 answered · 0 sent", "omp");
    anchor(&mut s, mx, 2, "Which retry policy should the charge client use?");
    let q = retry("key");
    framed(&mut s, mx, 3, cw, "card", &|t, ix, yy, iw| yy + question(t, ix, yy, iw, &q));
    keybar(&mut s, 29, &[("↑↓", "option"), ("Space", "pick"), ("→", "open"), ("Enter", "answer")], &[("q", "close")]);
    s
}

fn goahead(scheme: Scheme, depth: Depth) -> Screen {
    let (mut s, mx, cw) = pane(100, 30, scheme, depth, "coupon-signout", "2 open · 1 answered · 0 sent", "Claude Code");
    anchor(&mut s, mx, 2, "Say go and I'll push to `coupon-signout` and open the PR.");
    let body = |t: &mut Screen, ix: i32, mut y: i32, iw: i32| {
        let risk = |t: &mut Screen, bx: i32, by: i32| {
            badge(t, bx - 3, by, "Pushes", Tone::Warning, "⚠", Some("risk"));
        };
        y += card_head(
            t,
            ix,
            y,
            iw,
            "Push to coupon-signout and open the PR?",
            "3 commits; the PR asks Sam to review.",
            "go-ahead",
            "2 min",
            CardStatus::New,
            Some(&risk),
        );
        y += 1;
        let line = |v: &[(&str, CodeTok)]| v.iter().map(|(a, b)| (a.to_string(), *b)).collect::<Vec<_>>();
        let lines = [
            line(&[("git", CodeTok::Cmd), (" push origin coupon-signout", CodeTok::Arg)]),
            line(&[
                ("gh", CodeTok::Cmd),
                (" pr create ", CodeTok::Arg),
                ("--reviewer", CodeTok::Flag),
                (" sam", CodeTok::Arg),
            ]),
        ];
        y += code_block(t, ix, y, iw, "Command", "bash", &lines, KeyState::Default) + 1;
        let mut cx = ix;
        for f in ["CartStore.ts", "auth.ts", "coupon.e2e.ts"] {
            let n = format!("file-{}", f.split('.').next().unwrap().to_lowercase());
            let mark = if t.nerd { COMMIT.0 } else { COMMIT.1 };
            cx += tag(t, cx, y, f, mark, false, Some(&n), false, "") + 1;
        }
        y += 2;
        hline(t, ix, y, iw, Tok::LineSoft, "─");
        y += 2;
        let mut cx = ix;
        cx += key_(t, cx, y, "Go", KeyVariant::Primary, KeyState::Focused, "▶", "go") + 2;
        cx += key_(t, cx, y, "Not now", KeyVariant::Secondary, KeyState::Default, "", "not-now") + 2;
        key_(t, cx, y, "Change", KeyVariant::Ghost, KeyState::Default, "", "change");
        put(t, ix + iw - 32, y, "Go sends at once; it asks first", Tok::FgSubtle, Attrs::NONE);
        y + 1
    };
    framed(&mut s, mx, 3, cw, "card", &body);
    composer(&mut s, mx, 24, cw, "Claude Code", "2 answers to send", false);
    keybar(&mut s, 29, &[("←→", "key"), ("Enter", "press"), ("C", "copy the command")], &[("q", "close")]);
    s
}

fn claim(scheme: Scheme, depth: Depth) -> Screen {
    let (mut s, mx, cw) = pane(100, 30, scheme, depth, "coupon-signout", "2 open · 1 answered · 0 sent", "Claude Code");
    anchor(&mut s, mx, 2, "Fixed: the coupon now survives a sign-out.");
    let body = |t: &mut Screen, ix: i32, mut y: i32, iw: i32| {
        y += card_head(
            t,
            ix,
            y,
            iw,
            "Fixed: the coupon survives a sign-out",
            "Sign out and back in on the dev server; the coupon stays in the cart.",
            "claim",
            "2 min",
            CardStatus::New,
            Some(&new_badge),
        );
        y += 1;
        segmented(t, ix, y, &CLAIM, Some(1), None, Some("pick"), false);
        y += 2;
        y += file_drop(
            t,
            ix,
            y,
            iw,
            "Attach a screenshot",
            "Drop or paste an image; its path goes with your answer.",
            false,
            None,
        );
        y += 1;
        let f = FieldView {
            value: "the coupon is gone after a second sign-out, only in Safari",
            placeholder: "What did you see?",
            focused: true,
            rows: 2,
            label: "What did you see?",
            cursor: true,
            ..Default::default()
        };
        y += field(t, ix, y, iw, &f, Some("note"));
        y
    };
    framed(&mut s, mx, 3, cw, "card", &body);
    composer(&mut s, mx, 24, cw, "Claude Code", "", false);
    keybar(
        &mut s,
        29,
        &[("Tab", "next"), ("⇧Tab", "back"), ("⌥Enter", "new line"), ("Esc", "leave the field")],
        &[("q", "close")],
    );
    s
}

fn quote(scheme: Scheme, depth: Depth) -> Screen {
    let (mut s, mx, cw) = pane(100, 30, scheme, depth, "coupon-signout", "2 open · 1 answered · 0 sent", "Claude Code");
    let y =
        2 + collapsed(
            &mut s,
            mx,
            2,
            cw,
            "Keep which coupon · An expired coupon",
            "2 answered",
            "questions",
            "2 min",
            "answered",
        ) + 1;
    let body = |t: &mut Screen, ix: i32, mut y: i32, iw: i32| {
        y += card_head(
            t,
            ix,
            y,
            iw,
            "Your quote",
            "From Claude Code · coupon-signout",
            "quote",
            "now",
            CardStatus::New,
            None,
        );
        y += 1;
        put(t, ix, y, "“", Tok::FgSubtle, Attrs::NONE);
        y += md(
            t,
            ix + 1,
            y,
            iw - 2,
            "It now waits for `auth.ready`, so a slow sign-in delays the cart by up to 2 s.”",
            Tok::Fg,
            false,
            false,
        );
        y += 1;
        segmented(t, ix, y, &QUOTE, Some(1), None, Some("pick"), false);
        y += 2;
        let f = FieldView {
            value: "2 s is too long on checkout; restore the cart at once and fetch the coupon after.",
            placeholder: "What's wrong?",
            focused: true,
            rows: 2,
            label: "What's wrong?",
            cursor: true,
            ..Default::default()
        };
        y += field(t, ix, y, iw, &f, Some("note"));
        y
    };
    framed(&mut s, mx, y, cw, "card", &body);
    composer(&mut s, mx, 24, cw, "Claude Code", "1 answer to send", false);
    keybar(
        &mut s,
        29,
        &[("Tab", "next"), ("⇧Tab", "back"), ("⌥Enter", "new line"), ("Esc", "leave the field")],
        &[("q", "close")],
    );
    s
}

fn states(scheme: Scheme, depth: Depth) -> Screen {
    let mut s = Screen::with_default_base(100, 30, scheme, depth);
    s.nerd = NERD.get();
    let (x, rx) = (2, 66);
    caps(&mut s, x, 0, "Keys · default, focused, pressed, disabled", Tok::FgSubtle);
    for (r, (variant, vname, label)) in [
        (KeyVariant::Primary, "primary", "Answer"),
        (KeyVariant::Secondary, "secondary", "Not now"),
        (KeyVariant::Ghost, "ghost", "Change"),
    ]
    .into_iter()
    .enumerate()
    {
        let ry = 2 + r as i32 * 3;
        put(&mut s, x, ry, vname, Tok::FgSubtle, Attrs::NONE);
        let mut cx = x + 11;
        for (st, sname) in [
            (KeyState::Default, "default"),
            (KeyState::Focused, "focused"),
            (KeyState::Pressed, "pressed"),
            (KeyState::Disabled, "disabled"),
        ] {
            cx += key_(&mut s, cx, ry, label, variant, st, "", &format!("{vname}-{sname}")) + 2;
        }
    }
    caps(&mut s, rx, 0, "Badges · card states", Tok::FgSubtle);
    let mut bx = rx;
    bx += badge(&mut s, bx, 2, "New", Tone::Accent, "", Some("badge-new")) + 1;
    badge(&mut s, bx, 2, "Answered", Tone::Success, "✓", Some("badge-answered"));
    let mut bx = rx;
    bx += badge(&mut s, bx, 4, "Acknowledged", Tone::Neutral, "✓", Some("badge-acknowledged")) + 1;
    badge(&mut s, bx, 4, "Pushes", Tone::Warning, "⚠", Some("badge-risk"));
    put(&mut s, rx + 1, 6, "◌", Tok::Accent, Attrs::NONE);
    grad(&mut s, rx + 3, 6, "Sending answer…", Attrs::NONE);
    s.region("sending", rx, 6, 18, 1);
    caps(&mut s, x, 10, "Segmented · picked, then a focused segment", Tok::FgSubtle);
    segmented(&mut s, x, 11, &STEP, Some(0), None, Some("seg-picked"), false);
    segmented(&mut s, x, 13, &STEP, Some(0), Some(1), Some("seg-focused"), false);
    caps(&mut s, rx, 8, "Chips · file, focused", Tok::FgSubtle);
    tag(&mut s, rx, 9, "coupon-gone.png", "⊡", true, Some("file-chip"), false, "~/Desktop");
    let mark = if s.nerd { COMMIT.0 } else { COMMIT.1 };
    tag(&mut s, rx + 1, 11, "CartStore.ts", mark, false, Some("tag-focused"), true, "");
    caps(&mut s, x, 15, "Option rows · ✶ recommended, focused row, Other while typing", Tok::FgSubtle);
    let (ox, ow, oy) = (x, 60, 16);
    outline(&mut s, ox, oy, ow, 5, Some("option-rows"));
    let surf = s.bg_at(ox + 1, oy + 1);
    if s.depth != Depth::Ansi16 {
        let c = s.tok(Tok::Hover2, surf);
        s.fill(ox + 1, oy + 1, ow - 2, 1, c);
    }
    side_focus(&mut s, ox, oy + 1, ow);
    put(&mut s, ox + 2, oy + 1, "○", Tok::LineStrong, Attrs::NONE);
    let cx = ox + 4 + put(&mut s, ox + 4, oy + 1, "Backoff, 3 tries", Tok::Fg, Attrs::BOLD) + 2;
    grad(&mut s, cx, oy + 1, "✶ Recommended", Attrs::NONE);
    put(&mut s, ox + ow - 4, oy + 1, "▾", Tok::FgSubtle, Attrs::NONE);
    put(&mut s, ox + 2, oy + 2, "○", Tok::LineStrong, Attrs::NONE);
    put(&mut s, ox + 4, oy + 2, "Fixed 1 s, 5 tries", Tok::Fg, Attrs::BOLD);
    put(&mut s, ox + 24, oy + 2, "Up to 5 s before the error shows.", Tok::FgMuted, Attrs::NONE);
    if s.depth != Depth::Ansi16 {
        let c = s.mix(s.tok(Tok::Accent, surf), surf, 0.07);
        s.fill(ox + 1, oy + 3, ow - 2, 3, c);
    }
    put(&mut s, ox + 2, oy + 4, "◉", Tok::Fg, Attrs::NONE);
    put(&mut s, ox + 4, oy + 4, "Other", Tok::Fg, Attrs::BOLD);
    let f = FieldView {
        value: "Backoff, but 2 tries: checkout gives up",
        focused: true,
        cursor: true,
        ..Default::default()
    };
    field(&mut s, ox + 11, oy + 3, ow - 12, &f, Some("other-typing"));
    caps(&mut s, rx, 13, "Answered card, folded", Tok::FgSubtle);
    card_frame(&mut s, rx, 14, 32, 1, Some("answered-card"));
    put(&mut s, rx + 2, 15, "✓", Tok::Success, Attrs::BOLD);
    put(&mut s, rx + 4, 15, "Retry policy", Tok::Fg, Attrs::BOLD);
    badge(&mut s, rx + 18, 15, "Fixed 1 s", Tone::Success, "✓", Some("answer-pill"));
    caps(&mut s, rx, 17, "Fields · idle, focused", Tok::FgSubtle);
    let f = FieldView { placeholder: "payco.test/wh/…", label: "Forwarding address", ..Default::default() };
    field(&mut s, rx, 18, 32, &f, Some("field-idle"));
    let f = FieldView {
        value: "payco.test/wh/acme-7f3a",
        label: "Forwarding address",
        focused: true,
        cursor: true,
        ..Default::default()
    };
    field(&mut s, rx, 21, 32, &f, Some("field-focused"));
    caps(&mut s, x, 23, "Inline alert · the go-ahead's confirm", Tok::FgSubtle);
    inline_alert(
        &mut s,
        x,
        24,
        60,
        Tone::Warning,
        "Push 3 commits to coupon-signout?",
        "Leo, Mia and Sam see them on GitHub once pushed; the agent opens the PR right after.",
        "⚠",
    );
    caps(&mut s, rx, 24, "Without round caps · focused", Tok::FgSubtle);
    s.round = false;
    let mut bx = rx + 1;
    bx += key_(&mut s, bx, 26, "Answer", KeyVariant::Primary, KeyState::Default, "", "half-primary") + 2;
    key_(&mut s, bx, 26, "Not now", KeyVariant::Secondary, KeyState::Focused, "", "half-focused");
    s.round = true;
    keybar(&mut s, 29, &[("Tab", "next"), ("Space", "pick"), ("Enter", "press"), ("Esc", "leave")], &[("q", "close")]);
    s
}

fn narrow(scheme: Scheme, depth: Depth) -> Screen {
    let mut s = Screen::with_default_base(60, 30, scheme, depth);
    s.nerd = NERD.get();
    let (mx, w) = (1, 57);
    put(&mut s, mx, 0, "payments-api", Tok::Fg, Attrs::BOLD);
    put(&mut s, mx + 14, 0, "2 open · 0 answered", Tok::FgMuted, Attrs::NONE);
    put(&mut s, mx + w - 6, 0, "●", Tok::Live, Attrs::NONE);
    put(&mut s, mx + w - 4, 0, "omp", Tok::FgSubtle, Attrs::NONE);
    s.region("feed-header", mx, 0, w, 1);
    let body = |t: &mut Screen, ix: i32, mut y: i32, iw: i32| {
        put(t, ix, y, "◌", Tok::FgSubtle, Attrs::BOLD);
        put(t, ix + 2, y, "Set up the Payco sandbox", Tok::Fg, Attrs::BOLD);
        caps(t, ix + iw - 13, y, "steps · 9 min", Tok::FgSubtle);
        put(t, ix + 2, y + 1, "omp tests the retry once both are done.", Tok::FgMuted, Attrs::NONE);
        y += 3;
        y += md(t, ix, y, iw, "**1.** Put `PAYCO_SANDBOX_KEY` in `.env.local`", Tok::Fg, false, false);
        segmented(t, ix + 3, y, &STEP, Some(0), None, Some("step-1-pick"), false);
        y += 2;
        hline(t, ix, y, iw, Tok::LineSoft, "─");
        y += 1;
        y += md(t, ix, y, iw, "**2.** Run `payco listen --forward localhost:4242/webhooks`", Tok::Fg, false, false) + 1;
        segmented(t, ix + 3, y, &STEP, Some(1), Some(1), Some("step-2-pick"), false);
        y += 2;
        let f = FieldView { placeholder: "Why not yet? (goes with your answer)", ..Default::default() };
        y += field(t, ix + 4, y, iw - 4, &f, Some("step-2-note"));
        y
    };
    framed(&mut s, mx, 2, w, "card", &body);
    composer(&mut s, mx, 24, w, "omp", "1 to send", false);
    scrollbar(&mut s, 59, 2, 26, 0, 22);
    keybar(&mut s, 29, &[("←→", "pick"), ("Tab", "next")], &[("q", "close")]);
    s
}

fn ask_button(scheme: Scheme, depth: Depth) -> Screen {
    let mut s = goahead(scheme, depth);
    let c = s.region_of("code").unwrap().clone();
    ask_mark(&mut s, c.x + c.w - 12, c.y, AskState::Sent, Some("code-asked"));
    let g = s.region_of("go").unwrap().clone();
    ask_box(&mut s, g.x - 1, g.y + 2, 64, "Button: Go", "Does it push the release tag too?", None, "ask");
    keybar(&mut s, 29, &[("Enter", "ask"), ("Esc", "cancel"), ("⌥Enter", "new line")], &[("q", "close")]);
    s
}

fn ask_option(scheme: Scheme, depth: Depth) -> Screen {
    let mut s = options(scheme, depth);
    let o = s.region_of("option-fixed").unwrap().clone();
    if s.depth != Depth::Ansi16 {
        let c = s.tok(Tok::Hover2, s.bg_at(o.x, o.y));
        s.fill(o.x, o.y, o.w, 1, c);
    }
    side_focus(&mut s, o.x - 1, o.y, o.w + 2);
    put(&mut s, o.x + 1, o.y, "○", Tok::LineStrong, Attrs::NONE);
    put(&mut s, o.x + 3, o.y, "Fixed 1 s, 5 tries", Tok::Fg, Attrs::BOLD);
    put(&mut s, o.x + 23, o.y, "Up to 5 s before the error shows.", Tok::FgMuted, Attrs::NONE);
    let b = s.region_of("option-backoff").unwrap().clone();
    ask_mark(&mut s, b.x + b.w - 30, b.y, AskState::Answered, Some("backoff-answered"));
    ask_box(&mut s, o.x, o.y + 1, o.w, "Option: Fixed 1 s, 5 tries", "", None, "ask");
    let panel = s.bgc(Tok::Panel, None);
    let w = s.w;
    s.put(0, 29, &" ".repeat(w as usize), None, Bg::Set(panel), Attrs::NONE);
    let bx = 1 + badge(&mut s, 1, 29, "Ask mode", Tone::Accent, "?", Some("ask-mode")) + 1;
    let c = s.fgc(Tok::FgSubtle, panel);
    s.put(bx, 29, "click what you want to ask about", c, Bg::Keep, Attrs::NONE);
    let fg = s.fgc(Tok::Fg, None);
    let kb = if s.depth == Depth::Ansi16 { Some(Color::Ansi(8)) } else { s.tok(Tok::KeyTop, panel) };
    s.put(w - 16, 29, " Esc ", fg, Bg::Set(kb), Attrs::NONE);
    let c = s.fgc(Tok::FgSubtle, panel);
    s.put(w - 10, 29, "leave", c, Bg::Keep, Attrs::NONE);
    s
}

// ---------- comparing ----------

fn hex(c: Option<Color>) -> Value {
    match c {
        None => Value::Null,
        Some(Color::Rgb(rgb)) => Value::String(rgb.hex()),
        Some(Color::Ansi(i)) => Value::String(TANGO[i as usize].hex()),
    }
}

fn check(name: &str, s: &Screen) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden").join(format!("{name}.json"));
    let doc: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!((doc["w"].as_i64().unwrap() as i32, doc["h"].as_i64().unwrap() as i32), (s.w, s.h), "{name}: size");
    let mut diffs = Vec::new();
    for (y, row) in doc["rows"].as_array().unwrap().iter().enumerate() {
        let chars: Vec<char> = row["text"].as_str().unwrap().chars().collect();
        let mut x = 0usize;
        for run in row["runs"].as_array().unwrap() {
            let n = run[0].as_u64().unwrap() as usize;
            for _ in 0..n {
                let cell = s.cell(x as i32, y as i32).unwrap();
                let want = (chars[x], run[1].clone(), run[2].clone(), run[3].as_str().unwrap().to_owned());
                let got = (cell.ch, hex(cell.fg), hex(cell.bg), cell.attrs.letters());
                if want != got && diffs.len() < 12 {
                    diffs.push(format!("  ({x},{y}) want {want:?} got {got:?}"));
                }
                x += 1;
            }
        }
    }
    let want_regions: Vec<String> = doc["regions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| format!("{} {} {} {} {}", r[0].as_str().unwrap(), r[1], r[2], r[3], r[4]))
        .collect();
    let got_regions: Vec<String> =
        s.regions.iter().map(|r| format!("{} {} {} {} {}", r.name, r.x, r.y, r.w, r.h)).collect();
    assert!(diffs.is_empty(), "{name}: cells differ from the approved design\n{}\n{}", diffs.join("\n"), s.plain());
    assert_eq!(want_regions, got_regions, "{name}: regions");
}

/// Checks a screen against its golden twice: with Unicode icons, then with Nerd Font icons (`nerd/`).
fn both(name: &str, draw: impl Fn() -> Screen) {
    NERD.set(false);
    check(name, &draw());
    NERD.set(true);
    check(&format!("nerd/{name}"), &draw());
}

const TC: Depth = Depth::TrueColor;
const D: Scheme = Scheme::Dark;

#[test]
fn k1_steps() {
    both("k1-steps", || steps(D, TC));
}

#[test]
fn k2_questions() {
    both("k2-questions", || questions(D, TC));
}

#[test]
fn k3_options() {
    both("k3-options", || options(D, TC));
}

#[test]
fn k4_goahead() {
    both("k4-goahead", || goahead(D, TC));
}

#[test]
fn k5_claim() {
    both("k5-claim", || claim(D, TC));
}

#[test]
fn k6_quote() {
    both("k6-quote", || quote(D, TC));
}

#[test]
fn q_light() {
    both("q-light", || options(Scheme::Light, TC));
}

#[test]
fn q_256() {
    both("q-256", || options(D, Depth::Ansi256));
}

#[test]
fn q_16() {
    both("q-16", || options(D, Depth::Ansi16));
}

#[test]
fn states_sheet() {
    both("states", || states(D, TC));
}

#[test]
fn narrow_pane() {
    both("narrow", || narrow(D, TC));
}

#[test]
fn ask_on_a_button() {
    both("ask-button", || ask_button(D, TC));
}

#[test]
fn ask_on_an_option() {
    both("ask-option", || ask_option(D, TC));
}
