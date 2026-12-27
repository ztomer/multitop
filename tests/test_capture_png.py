"""tools/capture_png.py turns a multitop frame into a page goh's capture check can read (MON.CAPTUREDECL).

The frame is ratatui's own buffer, dumped cell by cell by `render_views` (symbol, fg, bg,
modifier bits); the rasteriser only paints it. These tests judge its output with the house's own
instrument (gates_of_heck checks/_capture_ink.py, the one the pre-push capture step runs), in
memory, so a rasteriser that drew nothing, or drew text in the background's colour, is red here
before it is red at a push.
"""

from __future__ import annotations

import importlib.util
import json
import os
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

# The modifier bits ratatui writes (ratatui-core style::Modifier).
REVERSED = 64
HIDDEN = 128


def _goh() -> Path:
    for candidate in (os.environ.get("GOH_DIR"), Path.home() / ".local" / "share" / "goh" / "root"):
        if candidate and (Path(candidate) / "checks" / "_capture_ink.py").is_file():
            return Path(candidate)
    msg = "no gates_of_heck checkout (GOH_DIR) -- the capture judge lives in its checks/"
    raise AssertionError(msg)


def _expect(ok: object, why: object = "") -> None:
    """`assert` without S101: the suite's assertion, which `python -O` cannot strip."""
    if not ok:
        raise AssertionError(why)


def _load(name: str, path: Path):
    spec = importlib.util.spec_from_file_location(name, path)
    _expect(spec is not None and spec.loader is not None, f"cannot load {path}")
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


capture_png = _load("capture_png", ROOT / "tools" / "capture_png.py")
ink = _load("_capture_ink", _goh() / "checks" / "_capture_ink.py")


def _grid(lines: list[str], fg: str = "Reset", bg: str = "Reset", modifier: int = 0) -> dict:
    cols = max(len(line) for line in lines)
    cells = [[ch, fg, bg, modifier] for line in lines for ch in line.ljust(cols)]
    return {"cols": cols, "rows": len(lines), "cells": cells}


def _judge(image) -> object:
    rgb = image.convert("RGB")
    return ink.measure(ink.golden_core.Image(rgb.width, rgb.height, rgb.tobytes()))


def _page(rows: int = 24, cols: int = 80) -> list[str]:
    line = "web-{:02d}  cpu {:3d}%  mem 21.0/32.0 GiB  load 0.42 0.51"
    return [line.format(r, r * 3 % 100).ljust(cols)[:cols] for r in range(rows)]


def test_a_page_of_text_is_a_page_in_both_schemes() -> None:
    for scheme in capture_png.SCHEMES:
        got = _judge(capture_png.rasterise(_grid(_page()), scheme))
        _expect(not got.blank, f"{scheme}: {got.say()}")


def test_a_frame_of_spaces_is_blank() -> None:
    # The other direction: the judge must be able to call a frame blank, or the test above
    # proves nothing about the rasteriser.
    got = _judge(capture_png.rasterise(_grid([" " * 80] * 24), "dark"))
    _expect(got.blank, got.say())


def test_hidden_text_is_not_drawn() -> None:
    got = _judge(capture_png.rasterise(_grid(_page(), modifier=HIDDEN), "dark"))
    _expect(got.blank, got.say())


def test_colours_resolve_like_a_terminal() -> None:
    _expect(capture_png.colour("#3C4D5E", (0, 0, 0)) == (0x3C, 0x4D, 0x5E))
    _expect(capture_png.colour("Reset", (1, 2, 3)) == (1, 2, 3))
    _expect(capture_png.colour("Red", (0, 0, 0)) == capture_png.ANSI16[1])
    _expect(capture_png.colour("9", (0, 0, 0)) == capture_png.ANSI16[9])
    # xterm's 6x6x6 cube and grey ramp
    _expect(capture_png.colour("16", (9, 9, 9)) == (0, 0, 0))
    _expect(capture_png.colour("231", (9, 9, 9)) == (255, 255, 255))
    _expect(capture_png.colour("232", (9, 9, 9)) == (8, 8, 8))


def test_a_braille_cell_is_drawn_dot_by_dot() -> None:
    """U+2801 is the top left dot alone, U+2880 the bottom right, U+2800 none: a glyph Menlo lacks was a box."""
    empty = capture_png.rasterise(_grid([" "]), "dark").tobytes()

    def dots(symbol: str) -> list[tuple[bool, bool]]:
        image = capture_png.rasterise(_grid([symbol]), "dark").convert("RGB")
        ground, (w, h) = image.getpixel((0, 0)), image.size
        lit = [(x, y) for x in range(w) for y in range(h) if image.getpixel((x, y)) != ground]
        return sorted({(x >= w // 2, y >= h // 2) for x, y in lit})

    _expect(capture_png.rasterise(_grid(["\u2800"]), "dark").tobytes() == empty)
    _expect(dots("\u2801") == [(False, False)], dots("\u2801"))
    _expect(dots("\u2880") == [(True, True)], dots("\u2880"))
    every = [(False, False), (False, True), (True, False), (True, True)]
    _expect(dots("\u28ff") == every, dots("\u28ff"))


def test_background_cells_paint_their_colour_and_reversed_swaps() -> None:
    plain = capture_png.rasterise(_grid([" "], bg="#102030"), "dark").convert("RGB")
    _expect(plain.getpixel((0, 0)) == (0x10, 0x20, 0x30))
    swapped = capture_png.rasterise(_grid([" "], fg="#A0B0C0", bg="#102030", modifier=REVERSED), "dark")
    _expect(swapped.convert("RGB").getpixel((0, 0)) == (0xA0, 0xB0, 0xC0))


def test_reset_background_follows_the_scheme() -> None:
    dark = capture_png.rasterise(_grid([" "]), "dark").convert("RGB").getpixel((0, 0))
    light = capture_png.rasterise(_grid([" "]), "light").convert("RGB").getpixel((0, 0))
    _expect(sum(dark) < sum(light))


def _frames(tmp_path: Path, names: list[str]) -> Path:
    frames = tmp_path / "frames"
    frames.mkdir()
    for name in names:
        (frames / f"{name}.json").write_text(json.dumps(_grid(_page())), encoding="utf-8")
    return frames


def test_main_writes_one_png_per_frame_and_scheme_minus_the_sparse_ones(tmp_path: Path) -> None:
    # On disk because the files are the subject: the PNGs are what goh's capture step reads.
    frames = _frames(tmp_path, ["panels", *capture_png.SPARSE_BY_DESIGN])
    out = tmp_path / "out"
    _expect(capture_png.main([str(frames), str(out)]) == 0)
    _expect(sorted(p.name for p in out.iterdir()) == ["panels-dark.png", "panels-light.png"])


def test_main_refuses_a_stale_sparse_entry(tmp_path: Path) -> None:
    _expect(capture_png.main([str(_frames(tmp_path, ["panels"])), str(tmp_path / "out")]) != 0)


def test_every_sparse_entry_is_a_screen_render_views_draws() -> None:
    views = (ROOT / "crates" / "multitop" / "tests" / "render_views.rs").read_text(encoding="utf-8")
    for name in capture_png.SPARSE_BY_DESIGN:
        _expect(f'name: "{name}"' in views, name)


def test_main_refuses_a_directory_with_no_frames(tmp_path: Path) -> None:
    _expect(capture_png.main([str(tmp_path), str(tmp_path / "out")]) != 0)
