#!/usr/bin/env python3
"""Writes the README's screenshots (docs/screenshots/*.png) from the renderer itself.

    python3 tools/shots.py            # render and write the PNGs and their manifest
    python3 tools/shots.py --check    # exit 1 when the renderer's output no longer matches the manifest
    python3 tools/shots.py --film answer --scheme dark --mode rich --to DIR [--frame window|none]
                                      # a scripted session: a PNG per frame, film.json, film.mp4 and film.webm

`cargo run --example shots` drives the app with bluedoc's feed fixtures and writes each frame's cells and, in the
rich mode, each card's chrome picture (the PNG the kitty writer sends). This draws the cells over the pictures the
way a terminal does: JetBrains Mono at 13 pt and 2x (16 x 34 px cells), a Nerd Font for the icon glyphs,
block, box-drawing and Powerline glyphs drawn to the cell as Ghostty draws them, inside a plain window frame.

Needs Pillow, JetBrains Mono and Symbols Nerd Font or any Nerd Font Mono (searched in the usual font folders and terminal app bundles;
--font and --nerd-font name the files). --check only runs the example and compares fingerprints, so it needs
neither. The manifest records a fingerprint of each shot's cells and where its pictures go: what a shot shows, not
its pixels. The pictures' own bytes stay out of it, since rasterising can differ by a pixel between platforms, so a
change only to the rich chrome's shapes needs a rerun by hand (tests/rich.rs covers the shapes).
"""
import argparse
import glob
import hashlib
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "docs" / "screenshots"
MANIFEST = OUT / "manifest.json"
PAD = 20                      # px between the window's edge and the cells (a terminal's padding, at 2x)
TITLE = 56                    # px of title bar (at 2x)
RADIUS = 20


def run_example(dest: Path, *extra: str) -> None:
    subprocess.run(["cargo", "run", "--quiet", "--locked", "-p", "horizon-a2ui-tui", "--example",
                    "shots", "--", *extra, str(dest)], cwd=ROOT, check=True, stdout=subprocess.DEVNULL)


def fingerprints(dump: Path) -> dict:
    out = {}
    for doc in sorted(dump.glob("*.json")):
        out[doc.stem] = hashlib.sha256(doc.read_bytes()).hexdigest()[:16]
    return out


# ---------- fonts ----------

FONT_DIRS = [Path.home() / "Library/Fonts", Path("/Library/Fonts"), Path("/System/Library/Fonts"),
             Path.home() / ".local/share/fonts", Path("/usr/share/fonts"), Path("/usr/local/share/fonts")]


def find(patterns: list) -> Path | None:
    for d in FONT_DIRS:
        for p in patterns:
            hits = sorted(glob.glob(str(d / "**" / p), recursive=True))
            if hits:
                return Path(hits[0])
    # terminals that bundle the icon font (Ghostty's renderer in Rex, for one)
    for p in patterns:
        hits = sorted(glob.glob(f"/Applications/*.app/Contents/Resources/**/{p}", recursive=True))
        if hits:
            return Path(hits[0])
    return None


# ---------- drawing ----------

def draw_glyph(d, ch: str, x: int, y: int, cw: int, ch_h: int, col, fonts) -> bool:
    """Block elements, box drawing and Powerline caps drawn to the cell, as terminals draw them. False: not one."""
    o = ord(ch)
    x1, y1 = x + cw, y + ch_h
    half_w, half_h = cw // 2, ch_h // 2
    blocks = {
        "▀": (x, y, x1, y + half_h), "▄": (x, y + half_h, x1, y1), "█": (x, y, x1, y1),
        "▌": (x, y, x + half_w, y1), "▐": (x + half_w, y, x1, y1),
        "▖": (x, y + half_h, x + half_w, y1), "▗": (x + half_w, y + half_h, x1, y1),
        "▘": (x, y, x + half_w, y + half_h), "▝": (x + half_w, y, x1, y + half_h),
        "▁": (x, y1 - ch_h // 8, x1, y1), "▔": (x, y, x1, y + ch_h // 8),
        "▕": (x1 - cw // 8, y, x1, y1), "▏": (x, y, x + cw // 8, y1),
    }
    if ch in blocks:
        d.rectangle([*blocks[ch][:2], blocks[ch][2] - 1, blocks[ch][3] - 1], fill=col)
        return True
    lw = 2                                 # a light line at 2x
    cx, cy = x + half_w, y + half_h
    if ch in "─┄":
        if ch == "─":
            d.rectangle([x, cy - lw // 2, x1 - 1, cy - lw // 2 + lw - 1], fill=col)
        else:
            seg = cw / 4
            for i in range(2):
                a = x + i * cw / 2 + seg / 4
                d.rectangle([a, cy - lw // 2, a + seg - 1, cy - lw // 2 + lw - 1], fill=col)
        return True
    if ch in "│┆┃":
        w = lw * 2 if ch == "┃" else lw
        if ch == "┆":
            seg = ch_h / 4
            for i in range(2):
                a = y + i * ch_h / 2 + seg / 4
                d.rectangle([cx - w // 2, a, cx - w // 2 + w - 1, a + seg - 1], fill=col)
        else:
            d.rectangle([cx - w // 2, y, cx - w // 2 + w - 1, y1 - 1], fill=col)
        return True
    if ch in "├┤":
        d.rectangle([cx - lw // 2, y, cx - lw // 2 + lw - 1, y1 - 1], fill=col)
        a, b = (cx, x1) if ch == "├" else (x, cx)
        d.rectangle([a, cy - lw // 2, b - 1, cy - lw // 2 + lw - 1], fill=col)
        return True
    if ch in "╭╮╰╯":
        r = min(half_w, half_h)
        # the arc's box, then the straight runs to the cell's edges
        if ch == "╭":
            box, start = (cx, cy, cx + 2 * r, cy + 2 * r), 180
            runs = [(cx + r, cy - lw // 2, x1, cy + lw - lw // 2), (cx - lw // 2, cy + r, cx + lw - lw // 2, y1)]
        elif ch == "╮":
            box, start = (cx - 2 * r, cy, cx, cy + 2 * r), 270
            runs = [(x, cy - lw // 2, cx - r, cy + lw - lw // 2), (cx - lw // 2, cy + r, cx + lw - lw // 2, y1)]
        elif ch == "╰":
            box, start = (cx, cy - 2 * r, cx + 2 * r, cy), 90
            runs = [(cx + r, cy - lw // 2, x1, cy + lw - lw // 2), (cx - lw // 2, y, cx + lw - lw // 2, cy - r)]
        else:
            box, start = (cx - 2 * r, cy - 2 * r, cx, cy), 0
            runs = [(x, cy - lw // 2, cx - r, cy + lw - lw // 2), (cx - lw // 2, y, cx + lw - lw // 2, cy - r)]
        d.arc([box[0] - lw / 2, box[1] - lw / 2, box[2] + lw / 2, box[3] + lw / 2], start, start + 90, fill=col,
              width=lw)
        for a, b, c, e in runs:
            if c > a and e > b:
                d.rectangle([a, b, c - 1, e - 1], fill=col)
        return True
    if o in (0xE0B4, 0xE0B6):
        # Powerline's round caps: a half disc the cell's height, its flat side on the fill's side
        if o == 0xE0B6:
            d.pieslice([x, y, x + 2 * cw, y1 - 1], 90, 270, fill=col)
        else:
            d.pieslice([x - cw, y, x1 - 1, y1 - 1], 270, 90, fill=col)
        return True
    if o in (0xE0B5, 0xE0B7):
        # their thin forms: the arcs of a focus ring's ends
        if o == 0xE0B7:
            d.arc([x + lw / 2, y + lw / 2, x + 2 * cw, y1 - lw / 2], 90, 270, fill=col, width=lw)
        else:
            d.arc([x - cw, y + lw / 2, x1 - lw / 2, y1 - lw / 2], 270, 90, fill=col, width=lw)
        return True
    return False


def text_glyph(d, ch: str, x: int, y: int, cw: int, ch_h: int, col, bold: bool, fonts, wide: bool) -> None:
    o = ord(ch)
    icon = 0xE000 <= o <= 0xF8FF or o >= 0xF0000
    if icon:
        # an icon from the Nerd Font, fitted to its cell, or to two when a space follows (as Ghostty does)
        box = fonts["nerd"].getbbox(ch)
        gw, gh = box[2] - box[0], box[3] - box[1]
        room = cw * (2 if wide else 1)
        k = min(room * 0.92 / max(gw, 1), ch_h * 0.62 / max(gh, 1))
        f2 = fonts["nerd_at"](max(8, int(fonts["size"] * k)))
        b2 = f2.getbbox(ch)
        gx = x + (room - (b2[2] - b2[0])) / 2 - b2[0]
        gy = y + (ch_h - (b2[3] - b2[1])) / 2 - b2[1]
        d.text((gx, gy), ch, font=f2, fill=col)
        return
    f = fonts["bold" if bold else "regular"]
    d.text((x + cw / 2, y + ch_h / 2 + fonts["baseline"]), ch, font=f, fill=col, anchor="ms")


def render(doc: dict, dump: Path, fonts: dict):
    from PIL import Image, ImageDraw
    cw, ch_h = doc["cell"]
    cols, rows = doc["w"], doc["h"]
    base, fg0 = doc["base"], doc["fg"]
    gw, gh = cols * cw, rows * ch_h
    grid = Image.new("RGBA", (gw, gh), base)
    # the rich mode's pictures go under the cells' backgrounds, as kitty places them (z under the backgrounds)
    for p in doc["pictures"]:
        pic = Image.open(dump / p["file"]).convert("RGBA")
        pic = pic.crop((0, p["srcRow"] * ch_h, p["cols"] * cw, (p["srcRow"] + p["rows"]) * ch_h))
        grid.alpha_composite(pic, (p["col"] * cw, p["row"] * ch_h))
    d = ImageDraw.Draw(grid)
    cells = doc["rows"]
    for y, row in enumerate(cells):
        for x, (ch, fg, bg, attrs, cont) in enumerate(row):
            if bg:
                d.rectangle([x * cw, y * ch_h, (x + 1) * cw - 1, (y + 1) * ch_h - 1], fill=bg)
    for y, row in enumerate(cells):
        for x, (ch, fg, bg, attrs, cont) in enumerate(row):
            if cont or ch == " ":
                continue
            fgc, bgc = fg or fg0, bg
            if "r" in attrs:
                fgc, bgc = (bg or base), (fg or fg0)
                d.rectangle([x * cw, y * ch_h, (x + 1) * cw - 1, (y + 1) * ch_h - 1], fill=bgc)
            if draw_glyph(d, ch, x * cw, y * ch_h, cw, ch_h, fgc, fonts):
                continue
            wide = x + 1 < len(row) and row[x + 1][0] == " "
            text_glyph(d, ch, x * cw, y * ch_h, cw, ch_h, fgc, "b" in attrs, fonts, wide)
            if "u" in attrs:
                d.rectangle([x * cw, (y + 1) * ch_h - 4, (x + 1) * cw - 1, (y + 1) * ch_h - 3], fill=fgc)
    return grid


def bare(grid, doc: dict):
    """The cells with the terminal's padding and nothing else."""
    from PIL import Image
    out = Image.new("RGBA", (grid.width + 2 * PAD, grid.height + 2 * PAD), doc["base"])
    out.alpha_composite(grid, (PAD, PAD))
    return out


def frame(grid, doc: dict):
    """A plain terminal window around the cells: a title bar with its three buttons, the terminal's padding."""
    from PIL import Image, ImageDraw
    dark = doc["scheme"] == "dark"
    w, h = grid.width + 2 * PAD, grid.height + 2 * PAD + TITLE
    win = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    mask = Image.new("L", (w, h), 0)
    ImageDraw.Draw(mask).rounded_rectangle([0, 0, w - 1, h - 1], RADIUS, fill=255)
    body = Image.new("RGBA", (w, h), doc["base"])
    bar = "#2b2b2e" if dark else "#e8e8ea"
    bd = ImageDraw.Draw(body)
    bd.rectangle([0, 0, w, TITLE - 1], fill=bar)
    bd.rectangle([0, TITLE - 1, w, TITLE - 1], fill="#3a3a3e" if dark else "#d2d2d6")
    for i, c in enumerate(("#ff5f57", "#febc2e", "#28c840")):
        cx = 30 + i * 40
        bd.ellipse([cx - 12, TITLE / 2 - 12, cx + 12, TITLE / 2 + 12], fill=c)
    body.alpha_composite(grid, (PAD, TITLE + PAD))
    win.paste(body, (0, 0), mask)
    edge = ImageDraw.Draw(win)
    edge.rounded_rectangle([0, 0, w - 1, h - 1], RADIUS, outline="#4a4a50" if dark else "#c8c8cc", width=2)
    return win


KEY = (255, 0, 255)            # the window's transparent corners, a colour the UI never uses


def small(img):
    """A 256-colour palette (median cut keeps the UI's near-white greys apart), the corners transparent: palette
    entry 0."""
    from PIL import Image
    rgb = Image.new("RGB", img.size, KEY)
    rgb.paste(img, (0, 0), img)
    q = rgb.quantize(colors=255, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE)
    # move the key colour to entry 0, so transparency=0 names it
    pal = q.getpalette()[: 255 * 3]
    entries = [tuple(pal[i:i + 3]) for i in range(0, len(pal), 3)]
    key = min(range(len(entries)), key=lambda i: sum((a - b) ** 2 for a, b in zip(entries[i], KEY)))
    order = [key] + [i for i in range(len(entries)) if i != key]
    remap = {old: new for new, old in enumerate(order)}
    out = q.point(lambda i: remap.get(i, i))
    out.putpalette([c for i in order for c in entries[i]])
    return out


def load_fonts(args):
    from PIL import ImageFont
    regular = args.font or find(["JetBrainsMono-Regular.ttf", "JetBrainsMonoNL-Regular.ttf"])
    nerd = args.nerd_font or find(["SymbolsNerdFont-Regular.ttf", "SymbolsNerdFontMono-Regular.ttf",
                                   "*NerdFontMono-Regular.ttf"])
    if not regular or not nerd:
        sys.exit("needs JetBrains Mono and a Nerd Font: install them or pass --font and --nerd-font")
    bold = regular.with_name(regular.name.replace("Regular", "Bold"))
    size = 26                                  # 13 pt at 2x
    return {"regular": ImageFont.truetype(str(regular), size),
            "bold": ImageFont.truetype(str(bold if bold.exists() else regular), size),
            "nerd": ImageFont.truetype(str(nerd), size), "size": size,
            "nerd_at": lambda s: ImageFont.truetype(str(nerd), s),
            "baseline": 9}


def film(args) -> None:
    """Plays a film from examples/shots.rs into args.to: frame-NNN.png, film.json (each frame's hold, what it shows,
    the stdout lines it wrote, a fingerprint of its cells), film.mp4 (on black) and film.webm (with alpha)."""
    import shutil
    dest = args.to
    dest.mkdir(parents=True, exist_ok=True)
    fonts = load_fonts(args)
    with tempfile.TemporaryDirectory() as tmp:
        dump = Path(tmp)
        run_example(dump, "--film", args.film, "--scheme", args.scheme, "--mode", args.mode)
        doc = json.loads((dump / "film.json").read_text())
        for old in dest.glob("frame-*.png"):
            old.unlink()
        lines = []
        for f in doc["frames"]:
            cells = json.loads((dump / f"{f['frame']}.json").read_text())
            grid = render(cells, dump, fonts)
            img = frame(grid, cells) if args.frame == "window" else bare(grid, cells)
            png = f"{f['frame']}.png"
            img.save(dest / png, optimize=True)
            f["png"] = png
            f["cells"] = hashlib.sha256((dump / f"{f['frame']}.json").read_bytes()).hexdigest()[:16]
            lines.append(f"file '{png}'\nduration {f['holdMs'] / 1000:.3f}")
        doc.update({"size": [img.width, img.height], "scale": 2, "cellPx": cells["cell"],
                    "cols": cells["w"], "rows": cells["h"], "frameStyle": args.frame,
                    "font": "JetBrains Mono 13 pt, Nerd Font icons",
                    "command": f"python3 tools/shots.py --film {args.film} --scheme {args.scheme} --mode {args.mode}"
                               f" --frame {args.frame} --to DIR"})
        (dest / "film.json").write_text(json.dumps(doc, indent=1, ensure_ascii=False) + "\n")
    if not shutil.which("ffmpeg"):
        print("no ffmpeg: wrote the frames and film.json only")
        return
    # the concat list repeats the last frame so its duration counts
    (dest / "frames.txt").write_text("\n".join(lines) + f"\nfile '{doc['frames'][-1]['png']}'\n")
    common = ["ffmpeg", "-y", "-loglevel", "error", "-f", "concat", "-safe", "0", "-i", "frames.txt"]
    subprocess.run([*common, "-vf", "fps=30,format=yuv420p", "-c:v", "libx264", "-crf", "18",
                    "-movflags", "+faststart", "film.mp4"], cwd=dest, check=True)
    subprocess.run([*common, "-vf", "fps=30,format=yuva420p", "-c:v", "libvpx-vp9", "-b:v", "0", "-crf", "28",
                    "-auto-alt-ref", "0", "film.webm"], cwd=dest, check=True)
    (dest / "frames.txt").unlink()
    for name in ("film.mp4", "film.webm"):
        print(f"{dest / name}: {(dest / name).stat().st_size // 1024} KB")


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--check", action="store_true", help="compare the renderer's output with the manifest")
    ap.add_argument("--font", type=Path, help="JetBrains Mono Regular (Bold is looked for beside it)")
    ap.add_argument("--nerd-font", type=Path, help="Symbols Nerd Font (or any Nerd Font Mono)")
    ap.add_argument("--film", help="play a film from examples/shots.rs (answer) instead of the stills")
    ap.add_argument("--scheme", choices=["dark", "light"], default="dark")
    ap.add_argument("--mode", choices=["rich", "cells"], default="rich")
    ap.add_argument("--frame", choices=["window", "none"], default="window", help="the film's window frame")
    ap.add_argument("--to", type=Path, help="the film's output folder")
    args = ap.parse_args()
    if args.film:
        if not args.to:
            sys.exit("--film needs --to")
        return film(args)
    with tempfile.TemporaryDirectory() as tmp:
        dump = Path(tmp)
        run_example(dump)
        prints = fingerprints(dump)
        if args.check:
            want = json.loads(MANIFEST.read_text()) if MANIFEST.exists() else {}
            stale = sorted(k for k in prints.keys() | want.keys() if prints.get(k) != want.get(k))
            if stale:
                print("stale screenshots (run python3 tools/shots.py):", ", ".join(stale))
                sys.exit(1)
            print("screenshots are current")
            return
        fonts = load_fonts(args)
        OUT.mkdir(parents=True, exist_ok=True)
        for doc_path in sorted(dump.glob("*.json")):
            doc = json.loads(doc_path.read_text())
            img = frame(render(doc, dump, fonts), doc)
            dest = OUT / f"{doc_path.stem}.png"
            small(img).save(dest, optimize=True, transparency=0)
            print(f"{dest.relative_to(ROOT)}: {img.width}x{img.height}, {dest.stat().st_size // 1024} KB")
        MANIFEST.write_text(json.dumps(prints, indent=1, sort_keys=True) + "\n")


if __name__ == "__main__":
    main()
