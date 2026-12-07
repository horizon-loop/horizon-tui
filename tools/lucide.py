#!/usr/bin/env python3
"""Writes crates/horizon-tui/src/lucide.rs: the Lucide icons the rich mode draws, as SVG elements (24-unit box,
stroke 2), from lucide-react's icon modules, and copies Lucide's licence next to them.

  python3 tools/lucide.py PATH/TO/node_modules/lucide-react
"""
import re
import shutil
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "crates/horizon-tui/src/lucide.rs"
# the icons HorizonUI's web components use where horizon-tui draws an icon
NAMES = ["check", "clock", "ban", "x", "pencil", "play", "send-horizontal", "globe", "arrow-up", "arrow-down",
         "triangle-alert", "info", "image", "file-text", "git-commit-horizontal", "copy", "plus", "search", "star",
         "trash-2", "link", "chevron-down", "chevron-up", "message-square", "upload", "circle-alert"]


def elements(src: str) -> str:
    out = []
    for tag, attrs in re.findall(r'\[\s*"(\w+)",\s*\{([^}]*)\}', src):
        kv = dict(re.findall(r'(\w+):\s*"([^"]*)"', attrs))
        kv.pop("key", None)
        out.append(f"<{tag} " + " ".join(f'{k}="{v}"' for k, v in kv.items()) + "/>")
    return "".join(out)


def main() -> None:
    pkg = Path(sys.argv[1])
    icons = pkg / "dist" / "esm" / "icons"
    version = re.search(r'"version":\s*"([^"]+)"', (pkg / "package.json").read_text()).group(1)
    rows = []
    for name in NAMES:
        body = elements((icons / f"{name}.mjs").read_text())
        rows.append(f'    ("{name}", r#"{body}"#),')
    OUT.write_text(
        "//! Lucide's icons (lucide-react " + version + ", ISC: assets/lucide/LICENSE) that the rich mode draws, as\n"
        "//! SVG elements in a 24-unit box, stroked 2 units with round caps and joins. Written by tools/lucide.py.\n\n"
        "/// Icon name and its SVG elements.\n"
        "pub const ICONS: &[(&str, &str)] = &[\n" + "\n".join(rows) + "\n];\n\n"
        "/// The SVG elements of a Lucide icon, by name.\n"
        "pub fn icon(name: &str) -> Option<&'static str> {\n"
        "    ICONS.iter().find(|(n, _)| *n == name).map(|(_, body)| *body)\n"
        "}\n")
    shutil.copy(pkg / "LICENSE", ROOT / "crates/horizon-tui/assets/lucide/LICENSE")
    print(f"{len(rows)} icons from lucide-react {version} in {OUT.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
