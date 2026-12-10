# Releasing horizon-a2ui-tui

The first version is 0.1.0. Raising the major or minor version needs the owner's yes.

1. Set `version` in the root `Cargo.toml` (`[workspace.package]`).
2. In `CHANGELOG.md`, rename `## Unreleased` to `## <version> — <date>`.
3. Pin `horizon-a2ui-core` to the horizon-gpui release tag that carries it: `tag = "vX.Y.Z"` in the root `Cargo.toml`. Then run `cargo update -p horizon-a2ui-core`.
4. Check: `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, `python3 tools/generate.py --check`, `python3 tools/shots.py --check` and `cargo deny --all-features --locked check advisories`.
5. Commit, then tag and push: `git tag v<version> && git push origin v<version>`.

The tag runs `.github/workflows/release.yml`:

- **build**: builds on macOS arm64 and x64, and on Linux x64 and arm64 (static, musl). It fails when the tag and the workspace version differ.
- **release**: the only job with `contents: write`. It attests build provenance for the tarballs. It publishes the GitHub release: the tarballs, their `.sha256` files, `horizon-a2ui-tui.rb`, and the changelog section as notes.
- **npm**: assembles `@horizonloop/a2ui-tui` and its four platform packages (`tools/npm-packages.mjs`). It publishes them with provenance, using the `npm` environment's `NPM_TOKEN` secret.

## Once, before the first release

- **npm**: in the repository settings, create the environment `npm` with the secret `NPM_TOKEN`, an npm automation token that can publish to the `@horizonloop` scope. The five packages are created by the first publish.
- **Homebrew**: create the public repository `horizon-loop/homebrew-tap` with a `Formula/` folder.

## Homebrew

Copy `horizon-a2ui-tui.rb` from the release into `horizon-loop/homebrew-tap` as `Formula/horizon-a2ui-tui.rb` and commit. After that, `brew install horizon-loop/tap/horizon-a2ui-tui` installs it, and `brew test horizon-a2ui-tui` runs `--version`.

## cargo

`cargo install --git https://github.com/horizon-loop/horizon-tui --tag v<version> horizon-a2ui-tui` builds from the tag. It needs nothing published.
