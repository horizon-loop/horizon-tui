#!/usr/bin/env python3
"""Print the Homebrew formula for a release: python3 tools/homebrew.py <version> <dist dir>.

Reads the SHA-256 of each release tarball from its `.sha256` file in <dist dir>. The formula goes in the
horizon-loop/homebrew-tap repository as Formula/horizon-a2ui-tui.rb (docs/RELEASING.md).
"""
import sys
from pathlib import Path

REPO = "https://github.com/horizon-loop/horizon-tui"
TARGETS = {
    ("macos", "arm"): "aarch64-apple-darwin",
    ("macos", "intel"): "x86_64-apple-darwin",
    ("linux", "arm"): "aarch64-unknown-linux-musl",
    ("linux", "intel"): "x86_64-unknown-linux-musl",
}


def main():
    version, dist = sys.argv[1], Path(sys.argv[2])
    tag = f"v{version}"

    def block(os_, cpu):
        target = TARGETS[(os_, cpu)]
        name = f"horizon-a2ui-tui-{tag}-{target}.tar.gz"
        sha = (dist / f"{name}.sha256").read_text().split()[0]
        return (f"    on_{cpu} do\n"
                f"      url \"{REPO}/releases/download/{tag}/{name}\"\n"
                f"      sha256 \"{sha}\"\n"
                f"    end\n")

    print(f'''# typed: strict
# frozen_string_literal: true

# horizon-a2ui-tui: the prebuilt release binaries, written by tools/homebrew.py in horizon-loop/horizon-tui.
class HorizonA2uiTui < Formula
  desc "A2UI 1.0 renderer for terminal panes, drawn with HorizonUI"
  homepage "{REPO}"
  version "{version}"
  license "Apache-2.0"

  on_macos do
{block("macos", "arm")}{block("macos", "intel")}  end

  on_linux do
{block("linux", "arm")}{block("linux", "intel")}  end

  def install
    bin.install "horizon-a2ui-tui"
  end

  test do
    assert_match version.to_s, shell_output("#{{bin}}/horizon-a2ui-tui --version")
  end
end''')


if __name__ == "__main__":
    main()
