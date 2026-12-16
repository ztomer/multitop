"""The checkers run without goh: this repo is public, goh is private, and CI's own runners cannot read it.

2026-12-16: tools/_house.py imported goh's TUI outright, every local gate was green, and the hosted CI job died
with "No module named 'tui'" in the first checker that counts a noun.
"""

from __future__ import annotations

import runpy
import sys
from pathlib import Path

HOUSE = Path(__file__).resolve().parent.parent / "tools" / "_house.py"


def test_the_house_module_answers_where_goh_is_absent(tmp_path, monkeypatch, capsys):
    monkeypatch.setenv("HOME", str(tmp_path))
    for name in ("GOH_DIR", "GOH"):
        monkeypatch.delenv(name, raising=False)
    monkeypatch.setattr(sys, "path", [p for p in sys.path if not (Path(p) / "tui" / "lib.py").exists()])
    for name in [m for m in sys.modules if m.split(".")[0] == "tui"]:
        monkeypatch.delitem(sys.modules, name)
    house = runpy.run_path(str(HOUSE))
    said = [house["counted"](n, "doc") for n in (0, 1, 2)]
    house["info"]("reads")
    house["ok"]("done")
    house["err"]("broke")
    out = capsys.readouterr()
    got = (said, out.out.splitlines(), out.err.splitlines())
    if got != (["0 docs", "1 doc", "2 docs"], ["reads", "done"], ["error: broke"]):
        raise AssertionError(got)
