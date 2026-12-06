# bluedoc feed fixtures

A2UI JSONL for the six bluedoc card kinds, the feed header and the composer, written by
`tools/feed-fixtures.py` from bluedoc's own `feed.py` `expand()`.

bluedoc revision: `f16aac9 2026-12-06`.

The header is the one-row form (a Row of three Texts) bluedoc agreed to; the composer is the Rex pane's.
Regenerate after bluedoc changes a preset, then run `cargo test -p horizon-a2ui-tui --test presets`.
