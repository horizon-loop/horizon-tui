#!/usr/bin/env python3
"""Write bluedoc's feed surfaces as A2UI JSONL fixtures for horizon-a2ui-tui's tests.

Stdlib only:

    python3 tools/feed-fixtures.py --bluedoc <bluedoc checkout>

Each of the six card kinds goes through bluedoc's own `skills/bluedoc/scripts/feed.py` `expand()`, with the cards
the approved horizon-tui design screens show, as a feed pane fetches them (`question_more`: Tell me more as the
Question's own field, moreText and morePlaceholder). The feed header is the one-row form bluedoc agreed to (a Row of three
Texts); the composer is the one bluedoc's Rex pane sends (`rex/bluedoc_feed/rexfeed.py` `compose_surface`).
Writes `crates/horizon-a2ui-tui/tests/fixtures/feed/*.jsonl` and notes bluedoc's revision in the README there.
"""
import argparse
import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "crates" / "horizon-a2ui-tui" / "tests" / "fixtures" / "feed"
CATALOG = "https://horizonui.dev/a2ui/v1/catalog.json"

RETRY = [
    {"id": "backoff", "label": "Backoff, 3 tries", "recommended": True,
     "description": "Waits 0.5 s, 1 s, then 2 s; a failed charge shows its error by 3.5 s.",
     "pros": ["Stays under the gateway's 10-per-second limit", "Rides out the usual 1–2 s blips"],
     "cons": ["Slowest failure: 3.5 s of spinner"], "effort": "low", "detail": "12 lines in `retry.ts`"},
    {"id": "fixed", "label": "Fixed 1 s, 5 tries", "description": "Up to 5 s before the error shows; bursts hit the rate limit."},
    {"id": "none", "label": "Fail fast, no retry", "description": "The error shows at once; about 2% of charges fail on flaky networks."},
]

CARDS = {
    "options": {"id": "c-options", "kind": "options", "text": "Which retry policy should the charge client use?",
                "why": "Recommend backoff: the gateway rate-limits bursts of retries.", "options": RETRY},
    "questions": {"id": "c-questions", "kind": "questions", "questions": [
        {"id": "keep", "text": "Keep which coupon when a guest cart merges in?",
         "why": "Recommend the higher discount: nobody loses a code they typed.",
         "options": [{"id": "higher", "label": "The higher discount", "recommended": True},
                     {"id": "signed", "label": "The signed-in cart's"}, {"id": "guest", "label": "The guest cart's"}]},
        {"id": "expired", "text": "An expired coupon: show a notice or drop it silently?",
         "why": "Recommend a notice: Mia asked for one in #1188.",
         "options": [{"id": "notice", "label": "Show a notice", "recommended": True},
                     {"id": "silent", "label": "Drop it silently"}]}]},
    "steps": {"id": "c-steps", "kind": "steps", "title": "Set up the Payco sandbox",
              "description": "omp tests the retry against it once both are done.", "steps": [
                  {"id": "key", "md": "Put `PAYCO_SANDBOX_KEY` in `.env.local`"},
                  {"id": "listen", "md": "Run `payco listen --forward localhost:4242/webhooks`",
                   "ask": "The forwarding address it prints", "placeholder": "payco.test/wh/…"}]},
    "goahead": {"id": "c-goahead", "kind": "goahead", "title": "Push to coupon-signout and open the PR?",
                "what": "3 commits; the PR asks Sam to review.", "risk": True, "riskLabel": "Pushes",
                "command": "git push origin coupon-signout\ngh pr create --reviewer sam",
                "files": ["CartStore.ts", "auth.ts", "coupon.e2e.ts"],
                "confirmTitle": "Push 3 commits to coupon-signout?",
                "confirmText": "Leo, Mia and Sam see them on GitHub once pushed; the agent opens the PR right after.",
                "confirmKey": "Push"},
    "claim": {"id": "c-claim", "kind": "claim", "text": "Fixed: the coupon survives a sign-out",
              "detail": "Sign out and back in on the dev server; the coupon stays in the cart.",
              "answer": {"pick": "broken"}},
    "quote": {"id": "c-quote", "kind": "quote", "quote": "It now waits for `auth.ready`, so a slow sign-in delays the cart by up to 2 s.",
              "from": "From Claude Code · coupon-signout", "answer": {"pick": "wrong"}},
}


def header():
    comps = [{"id": "root", "component": "Row", "justify": "spaceBetween", "children": ["title", "counts", "agent"]},
             {"id": "title", "component": "Text", "text": {"@path": "/title"}},
             {"id": "counts", "component": "Text", "text": {"@path": "/counts"}},
             {"id": "agent", "component": "Text", "variant": "caption", "text": {"@path": "/agent"}}]
    return [{"version": "1.0", "createSurface": {"surfaceId": "feed", "catalogId": CATALOG}},
            {"version": "1.0", "updateComponents": {"surfaceId": "feed", "components": comps}},
            {"version": "1.0", "updateDataModel": {"surfaceId": "feed", "path": "/", "value": {
                "title": "coupon-signout", "counts": "2 open · 1 answered · 0 sent", "agent": "Claude Code is listening"}}}]


def compose(rexfeed):
    # the Send key's label as the pane binds it, for the header's one answered card
    return rexfeed.compose_surface("Claude Code", "", rexfeed.send_label({"answered": 1}))


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--bluedoc", type=Path, required=True, help="a bluedoc checkout (its skills/bluedoc/scripts/feed.py)")
    ap.add_argument("--panes", type=Path, help="a bluedoc-panes checkout, for the Rex composer (rex/bluedoc_feed)")
    args = ap.parse_args()
    sys.path.insert(0, str(args.bluedoc / "skills" / "bluedoc" / "scripts"))
    import feed  # noqa: E402  (bluedoc's)
    OUT.mkdir(parents=True, exist_ok=True)
    # the surfaces a feed pane fetches (?via=pane): Tell me more as the Question's own field (moreText)
    pane = feed.question_more(True)
    pane.__enter__()
    for kind, card in CARDS.items():
        msgs = feed.expand(card)
        (OUT / f"{kind}.jsonl").write_text("".join(json.dumps(m, ensure_ascii=False) + "\n" for m in msgs))
    # the same cards once answered, as bluedoc's store expands them after the answer is saved
    answered = {
        "goahead": dict(CARDS["goahead"], answer={"pick": "go", "done": True, "doneText": "Sent at once"}),
        "questions": dict(CARDS["questions"], answer={"keep": {"value": ["higher"], "status": "answered"},
                                                      "expired": {"value": ["notice"], "status": "answered"}}),
    }
    for kind, card in answered.items():
        msgs = feed.expand(card)
        (OUT / f"{kind}-answered.jsonl").write_text("".join(json.dumps(m, ensure_ascii=False) + "\n" for m in msgs))
    (OUT / "header.jsonl").write_text("".join(json.dumps(m, ensure_ascii=False) + "\n" for m in header()))
    if args.panes:
        sys.path.insert(0, str(args.panes / "rex" / "bluedoc_feed"))
        import rexfeed  # noqa: E402
        msgs = compose(rexfeed)
        (OUT / "compose.jsonl").write_text("".join(json.dumps(m, ensure_ascii=False) + "\n" for m in msgs))
    rev = subprocess.run(["git", "-C", str(args.bluedoc), "log", "-1", "--format=%h %cd", "--date=short"],
                         capture_output=True, text=True).stdout.strip() or "unknown"
    (OUT / "README.md").write_text(
        "# bluedoc feed fixtures\n\n"
        "A2UI JSONL for the six bluedoc card kinds, the feed header and the composer, written by\n"
        "`tools/feed-fixtures.py` from bluedoc's own `feed.py` `expand()`. `*-answered.jsonl` are the go-ahead and\n"
        "questions cards after their answer is saved (their components change, so a host rebuilds them).\n\n"
        f"bluedoc revision: `{rev}`.\n\n"
        "The header is the one-row form (a Row of three Texts) bluedoc agreed to; the composer is the Rex pane's.\n"
        "Regenerate after bluedoc changes a preset, then run `cargo test -p horizon-a2ui-tui --test presets`.\n")
    print("wrote", ", ".join(sorted(p.name for p in OUT.iterdir())))


if __name__ == "__main__":
    main()
