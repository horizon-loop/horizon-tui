# horizon-tui

HorizonUI for terminals, and `horizon-a2ui-tui`: an A2UI 1.0 renderer for a terminal pane.

- `crates/horizon-tui`: the library. It turns HorizonUI's tokens into terminal colours and provides a cell grid. Its widgets are the approved terminal designs: rounded outline cards, pills with round caps, outlined fields with the label in the top border, and focus drawn as an outline. `views.rs` maps a catalog component name and its resolved props to a drawing.
- `crates/horizon-a2ui-tui`: the binary. A host pipes A2UI messages to its stdin. It draws the pane on `/dev/tty`, takes keys and the pointer from there, and writes what the user does to stdout. A2UI runs in `horizon-a2ui-core`, the engine HorizonUI's GPUI renderer uses; the A2UI conformance suites are its tests.

## Screenshots

These are the renderer's own output, not screen captures: `tools/shots.py` drives the pane with bluedoc's feed cards and draws its cells, and in the rich mode its kitty pictures, the way a typical terminal would. That means JetBrains Mono at 13 pt on a 2x display, Nerd Font icons and a 100-column pane.

The rich mode, in terminals that speak kitty graphics, puts HorizonUI's chrome under the terminal's text. Every other terminal gets the same layout drawn in cells. Here, Tell me more is picked, so its field is open.

| | Dark | Light |
| --- | --- | --- |
| Rich | <img src="docs/screenshots/options-rich-dark.png" width="400" alt="Options card, rich mode, dark"> | <img src="docs/screenshots/options-rich-light.png" width="400" alt="Options card, rich mode, light"> |
| Cells | <img src="docs/screenshots/options-cells-dark.png" width="400" alt="Options card, cells, dark"> | <img src="docs/screenshots/options-cells-light.png" width="400" alt="Options card, cells, light"> |

<details>
<summary>A go-ahead and a steps card</summary>

| | Dark | Light |
| --- | --- | --- |
| Rich | <img src="docs/screenshots/goahead-steps-rich-dark.png" width="400" alt="Go-ahead and steps cards, rich mode, dark"> | <img src="docs/screenshots/goahead-steps-rich-light.png" width="400" alt="Go-ahead and steps cards, rich mode, light"> |
| Cells | <img src="docs/screenshots/goahead-steps-cells-dark.png" width="400" alt="Go-ahead and steps cards, cells, dark"> | <img src="docs/screenshots/goahead-steps-cells-light.png" width="400" alt="Go-ahead and steps cards, cells, light"> |

</details>

Point and ask (`--asks`): ⌥-click an option and type a question about it.

<img src="docs/screenshots/ask-rich-dark.png" width="600" alt="The ask field open on an option, rich mode, dark">

## Install

| Channel | Command |
| --- | --- |
| Homebrew | `brew install horizon-loop/tap/horizon-a2ui-tui` |
| npm | `npm install -g @horizonloop/a2ui-tui` |
| cargo | `cargo install --git https://github.com/horizon-loop/horizon-tui horizon-a2ui-tui` |
| GitHub Releases | tarballs for macOS (arm64, x64) and Linux (arm64, x64, static) with SHA-256 sums and build provenance |

## Run

```sh
my-host | horizon-a2ui-tui --data-changes --asks
horizon-a2ui-tui --probe        # what this terminal supports, as JSON
```

| Flag | What it does |
| --- | --- |
| `--color auto\|truecolor\|256\|16` | Colour depth. Detected from `COLORTERM`, `TERM` and `TERM_PROGRAM`. |
| `--theme auto\|dark\|light` | Scheme. Taken from the terminal's background, asked for with OSC 11. |
| `--caps auto\|round\|half` | Pill ends. Round Powerline caps in kitty, WezTerm, Ghostty, Rex and Herdr panes; half blocks elsewhere. A Herdr pane is detected by `HERDR_PANE_ID` (the herdr multiplexer) or `HC_TERMINAL_ID` (Herdr.app, whose panes are herdr-core terminals), not the `TERM_PROGRAM` it inherits. |
| `--icons auto\|nerd\|unicode` | Icons. Material Design glyphs from Symbols Nerd Font in the terminals that ship it (the round-cap terminals above), Unicode elsewhere. |
| `--mouse on\|off` | Pointer input. On by default. |
| `--ascii` | Avoid Unicode beyond ASCII where possible. |
| `--data-changes` | Also write `dataModelChanged` for each edit, and `close` on quit (bluedoc's extras). |
| `--asks` | Point and ask: `?` on the focused element, `A` for ask mode, or ⌥-click any element (holding ⌥ tints what a click would ask about); writes `ask` lines. |
| `--bell` | A `notify` line also rings the terminal bell. Off by default. |
| `--graphics auto\|kitty\|off` | Chrome as cells, or as kitty pictures under the terminal's text (the rich mode). Kitty where the terminal answers kitty's query and reports its cell size (CSI 16 t), asked once at startup, 600 ms at most. tmux, 16 colours and `--ascii` get cells without asking; Herdr panes are asked like any terminal (Herdr.app's answer kitty). |
| `--probe` | Print what the terminal supports as JSON, then exit; `rich` and `richWhy` give the graphics decision. |

## The host contract

**stdin** carries A2UI 1.0 server messages, one JSON object per line: `createSurface`, `updateComponents`, `updateDataModel`, `deleteSurface`, `callRendererFunction`. Validation is strict: a message that breaks the catalog changes nothing and is reported as an `error` line. Surfaces stack top to bottom in the order they were created. `updateComponents` only adds or replaces components, so a list that drops some leaves them unreachable, and strict validation rejects it. To change a surface's structure, send `deleteSurface` and then its full messages, as bluedoc's web feed does. A surface re-created right after its deletion keeps its place, its pin and the focus. The catalogs are A2UI's Basic Catalog and HorizonUI's (`https://horizonui.dev/a2ui/v1/catalog.json`).

**Control lines** come on stdin beside A2UI, each `{"version":"1.0","<name>":{…}}`. They never reach the A2UI engine.

| Line | Body | Effect |
| --- | --- | --- |
| `focus` | `{surfaceId, componentId?}` | Focuses that element and scrolls it into view. |
| `notify` | `{title, body}` | Posts a notification (OSC 9 and 777); with `--bell` it also rings the terminal bell. |
| `status` | `{text}` | Shows one host line above the key bar; empty text clears it. |
| `fold` | `{surfaceId, folded}` | Folds the card to one row with Show. |
| `readOnly` | `{surfaceId, readOnly}` | The card takes no input. |
| `pin` | `{surfaceId, at: "bottom"}` | Keeps the surface under the scrolling ones (a composer). |
| `place` | `{surfaceId, before?}` | Moves the surface before another one, or to the end. |
| `copy` | `{text}` | Puts text on the clipboard (OSC 52). |
| `askState` | `{surfaceId, componentId, value?, state}` | Sets an asked element's marker: `sent`, `answered`, or none to clear it. |
| `marks` | `{surfaceId, componentId, marks: [{id, text}]}` | Underlines those ranges of a Markdown component's text and makes them focusable. |
| `meta` | `{surfaceId, kind?, badge?, badgeTone?, when?}` | The card's eyebrow, the row above it: its kind in caps, a badge (accent unless `badgeTone`), the time at the right. All empty clears it. |

**stdout** carries one JSON line per thing the user does:

- `action`: a button press, a Question's submit, or files pasted on a FileDrop (`onFiles`, context `files: [{name, size, type, path}]`). The context's bindings are resolved.
- `error`: a message the engine rejected.
- `dataModelChanged {surfaceId, path, value}`: an edit (with `--data-changes`).
- `ask {surfaceId, componentId, type, path?, value?, label, text}`: a question about an element (with `--asks`). `value` is the option or segment; `label` names the element as bluedoc's web feed does (`Button: Go`, `Option: Fixed 1 s, 5 tries`).
- `mark {surfaceId, componentId, id}`: Enter on a mark.
- `close {}`: the user closed the pane (with `--data-changes`).

When stdout is a terminal (no host), these lines show in the pane's status line instead.

**Keys**: `Tab` and `⇧Tab` move through elements. `[` and `]` move between cards. Arrow keys move inside an element. `Space` picks, `Enter` presses or edits. `Esc` leaves a field. `PgUp`/`PgDn`, `Home` and `End` scroll. `C` copies a card's command. `q` closes. The key bar shows the keys for whatever has the focus.

## Develop

```sh
cargo test --workspace                    # golden screens, presets, the host contract, a pty run
python3 tools/generate.py                 # theme.rs from HorizonUI's tokens (--check in CI)
python3 tools/feed-fixtures.py --bluedoc <bluedoc checkout> --panes <bluedoc-panes checkout>
python3 tools/shots.py                    # docs/screenshots (needs Pillow, JetBrains Mono and a Nerd Font; --check in CI)
```

`crates/horizon-tui/tests/golden/` holds the approved design screens as cell grids. HorizonUI's design painter writes them (`plans/horizon-tui-design.paint.py --cells`), and the widgets must reproduce them cell for cell.

## License

Apache-2.0. See `LICENSE` and `NOTICE`.
