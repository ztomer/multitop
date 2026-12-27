#!/usr/bin/env python3
"""Paint multitop's rendered frames as PNGs, offscreen (MON.CAPTUREDECL, goh GOH.CAPTUREDECLARED).

    capture_png.py FRAMES_DIR OUT_DIR

FRAMES_DIR holds `<screen>.json` files written by `cargo test --test render_views` when
MULTITOP_VIEWS_CELLS names a directory: ratatui's own buffer after `multitop::ui::draw`, one
`[symbol, fg, bg, modifier bits]` per cell, colours as ratatui prints them (`Reset`, `Red`,
`#RRGGBB`, `123`). This file only PAINTS that buffer -- the layout, the text and the colours are
the app's renderer's, never a second copy -- once over a dark terminal and once over a light one,
because `Reset` is the terminal's own colour and the app must read on both (light_terminal_check).

Never a screen grab: nothing here touches a display, so it needs no Screen Recording grant and
works headless. tools/capture_ui.sh is the GOH_CAPTURE command that drives both halves.
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

Rgb = tuple[int, int, int]

# A terminal's two defaults, the colour ratatui's `Reset` defers to.
SCHEMES: dict[str, tuple[Rgb, Rgb]] = {
    "dark": ((0xF8, 0xF8, 0xF2), (0x1E, 0x1F, 0x29)),  # fg, bg
    "light": ((0x1E, 0x1F, 0x29), (0xFA, 0xFA, 0xF7)),
}

# xterm's first sixteen, in ratatui's order (Black..Gray, DarkGray..White).
ANSI16: list[Rgb] = [
    (0, 0, 0), (205, 0, 0), (0, 205, 0), (205, 205, 0), (0, 0, 238), (205, 0, 205), (0, 205, 205),
    (229, 229, 229), (127, 127, 127), (255, 0, 0), (0, 255, 0), (255, 255, 0), (92, 92, 255),
    (255, 0, 255), (0, 255, 255), (255, 255, 255),
]  # fmt: skip
NAMED = [
    "Black", "Red", "Green", "Yellow", "Blue", "Magenta", "Cyan", "Gray",
    "DarkGray", "LightRed", "LightGreen", "LightYellow", "LightBlue", "LightMagenta", "LightCyan", "White",
]  # fmt: skip
CUBE_FIRST, GREY_FIRST = 16, 232  # xterm: 6x6x6 colour cube, then a 24-step grey ramp
CUBE_SIDE = 6

# ratatui-core style::Modifier bits
BOLD, DIM, UNDERLINED, REVERSED, HIDDEN = 1, 2, 8, 64, 128

# Frames that are near-empty ON PURPOSE, each with why. goh's capture judge reads every PNG and a
# by-design empty frame would be red there, so it is not painted; an entry naming a frame that no
# longer exists is an error, so the list only holds what is still true.
SPARSE_BY_DESIGN = {
    "filtering-no-matches": "the filter's empty state: two centred lines over the emptied grid",
}

# The graphs are braille, which Menlo has no glyphs for: each cell came out as an empty box.
# Bit n of the offset is dot n + 1, at (column, row) of the cell.
BRAILLE_FIRST, BRAILLE_COUNT = 0x2800, 256
BRAILLE_DOTS = ((0, 0), (0, 1), (0, 2), (1, 0), (1, 1), (1, 2), (0, 3), (1, 3))

FONT_PX = 16
FONTS = (  # (path, regular index, bold index): Menlo on macOS, DejaVu on Linux
    ("/System/Library/Fonts/Menlo.ttc", 0, 1),
    ("/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf", 0, 0),
)


def colour(name: str, default: Rgb) -> Rgb:
    """One ratatui colour as RGB; `Reset` is the terminal's own, `default`."""
    if name == "Reset":
        return default
    if name.startswith("#"):
        value = int(name[1:], 16)
        return (value >> 16 & 0xFF, value >> 8 & 0xFF, value & 0xFF)
    if name in NAMED:
        return ANSI16[NAMED.index(name)]
    index = int(name)
    if index < CUBE_FIRST:
        return ANSI16[index]
    if index < GREY_FIRST:
        r, rest = divmod(index - CUBE_FIRST, CUBE_SIDE * CUBE_SIDE)
        g, b = divmod(rest, CUBE_SIDE)
        return tuple(0 if v == 0 else 55 + 40 * v for v in (r, g, b))  # type: ignore[return-value]
    grey = 8 + 10 * (index - GREY_FIRST)
    return (grey, grey, grey)


def _fonts() -> tuple[ImageFont.FreeTypeFont, ImageFont.FreeTypeFont]:
    for path, regular, bold in FONTS:
        if Path(path).is_file():
            return (
                ImageFont.truetype(path, FONT_PX, index=regular),
                ImageFont.truetype(path, FONT_PX, index=bold),
            )
    plain = ImageFont.load_default(FONT_PX)
    return plain, plain


def _blend(a: Rgb, b: Rgb) -> Rgb:
    return ((a[0] + b[0]) // 2, (a[1] + b[1]) // 2, (a[2] + b[2]) // 2)


def _braille(draw: ImageDraw.ImageDraw, cell: tuple[int, int, int, int], bits: int, fg: Rgb) -> None:
    """The dots of one braille cell, as a terminal draws them itself."""
    x, y, width, height = cell
    for bit, (column, row) in enumerate(BRAILLE_DOTS):
        if bits >> bit & 1:
            left, top = x + (4 * column + 1) * width // 8, y + (8 * row + 2) * height // 32
            draw.rectangle((left, top, left + 2, top + 2), fill=fg)


def rasterise(grid: dict, scheme: str) -> Image.Image:
    """Paint one frame (`{"cols", "rows", "cells"}`) over the scheme's terminal colours."""
    default_fg, default_bg = SCHEMES[scheme]
    regular, bold = _fonts()
    ascent, descent = regular.getmetrics()
    cell_w, cell_h = round(regular.getlength("M")), ascent + descent
    cols, rows = grid["cols"], grid["rows"]
    image = Image.new("RGB", (cols * cell_w, rows * cell_h), default_bg)
    draw = ImageDraw.Draw(image)
    for i, (symbol, fg_name, bg_name, modifier) in enumerate(grid["cells"]):
        x, y = (i % cols) * cell_w, (i // cols) * cell_h
        fg, bg = colour(fg_name, default_fg), colour(bg_name, default_bg)
        if modifier & REVERSED:
            fg, bg = bg, fg
        if modifier & DIM:
            fg = _blend(fg, bg)
        draw.rectangle((x, y, x + cell_w - 1, y + cell_h - 1), fill=bg)
        if modifier & HIDDEN or not symbol.strip():
            continue
        if len(symbol) == 1 and 0 <= ord(symbol) - BRAILLE_FIRST < BRAILLE_COUNT:
            _braille(draw, (x, y, cell_w, cell_h), ord(symbol) - BRAILLE_FIRST, fg)
            continue
        draw.text((x, y), symbol, fill=fg, font=bold if modifier & BOLD else regular)
        if modifier & UNDERLINED:
            draw.line((x, y + cell_h - 2, x + cell_w - 1, y + cell_h - 2), fill=fg)
    return image


def main(argv: list[str]) -> int:
    """Write `<screen>-<scheme>.png` into OUT_DIR for every frame in FRAMES_DIR."""
    if len(argv) != 2:  # noqa: PLR2004 -- the two operands of the usage line
        print(__doc__, file=sys.stderr)
        return 2
    frames, out = Path(argv[0]), Path(argv[1])
    found = sorted(frames.glob("*.json"))
    if not found:
        print(f"capture_png: no frames in {frames} -- did render_views run with MULTITOP_VIEWS_CELLS?", file=sys.stderr)
        return 1
    stale = sorted(set(SPARSE_BY_DESIGN) - {p.stem for p in found})
    if stale:
        print(f"capture_png: SPARSE_BY_DESIGN names frames render_views no longer draws: {stale}", file=sys.stderr)
        return 1
    out.mkdir(parents=True, exist_ok=True)
    found = [p for p in found if p.stem not in SPARSE_BY_DESIGN]
    for path in found:
        grid = json.loads(path.read_text(encoding="utf-8"))
        for scheme in SCHEMES:
            rasterise(grid, scheme).save(out / f"{path.stem}-{scheme}.png")
    print(f"capture_png: {len(found)} frames x {len(SCHEMES)} schemes into {out}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
