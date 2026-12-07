# bluedoc feed fixtures

A2UI JSONL for the six bluedoc card kinds, the feed header and the composer, written by
`tools/feed-fixtures.py` from bluedoc's own `feed.py` `expand()`. `*-answered.jsonl` are the go-ahead and
questions cards after their answer is saved (their components change, so a host rebuilds them).

bluedoc revision: `d51a336 2026-12-07`.

The header is the one-row form (a Row of three Texts) bluedoc agreed to; the composer is the Rex pane's.
Regenerate after bluedoc changes a preset, then run `cargo test -p horizon-a2ui-tui --test presets`.
