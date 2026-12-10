# Changelog

## 0.1.0 — 2026-12-10

The first release.

### Added

- `horizon-tui`: HorizonUI for terminals. It maps HorizonUI's tokens to terminal colours at any depth (truecolor, 256, 16), and draws the approved terminal designs in a cell grid: cards, pills with round or half-block caps, fields, the Question with its options, Other and Tell me more, segmented controls, code blocks, alerts, tags and file drops.
- `horizon-a2ui-tui`: the A2UI 1.0 renderer for terminal panes. A host pipes A2UI messages to stdin; the pane draws on `/dev/tty` and writes what the user does to stdout as JSON lines (actions, data model changes, errors). It uses `horizon-a2ui-core` from horizon-gpui, with HorizonUI's catalog and A2UI's Basic Catalog.
- Rich mode (`--graphics`): in terminals that answer kitty's graphics query, each card's chrome is a picture under the terminal's text, at HorizonUI's own heights. Other terminals get the same layout in cells.
- Point and ask (`--asks`): `?` on the focused element, ask mode, or ⌥-click on any element writes an `ask` line naming it, as bluedoc's web feed does.
- Nerd Font icons where the terminal ships them (`--icons`), Unicode elsewhere. Round Powerline caps in kitty, WezTerm, Ghostty, Rex and Herdr panes (`--caps`).
- Control lines for hosts: `focus`, `notify`, `status`, `fold`, `readOnly`, `pin`, `place`, `copy`, `askState`, `marks`, `meta`.
- `--probe` prints what the terminal supports as JSON.
- Prebuilt binaries for macOS (arm64, x64) and Linux (arm64, x64, static), through GitHub Releases, Homebrew and npm.
