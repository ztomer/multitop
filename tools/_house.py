"""goh's house TUI for the Python tools here, found through GOH_DIR in this one place.

A tool imports its marks (`info`, `ok`, `err`) and its counting helper (`counted`) from here, so no
tool draws its own mark or hedges a plural. goh is private and this repo is public: where goh is not
installed (a contributor's clone, the hosted CI job) the same names print plain words without marks.
"""

from __future__ import annotations

import os
import sys
from pathlib import Path

sys.path.insert(0, os.environ.get("GOH_DIR") or os.environ.get("GOH") or str(Path.home() / ".local/share/goh/root"))
try:
    from tui.lib import counted, err, info, ok
except ModuleNotFoundError:

    def counted(n: int, singular: str) -> str:
        return f"{n} {singular}" if n == 1 else f"{n} {singular}s"

    def info(message: str) -> None:
        print(message, flush=True)

    ok = info

    def err(message: str) -> None:
        print(f"error: {message}", file=sys.stderr, flush=True)


__all__ = ["counted", "err", "info", "ok"]
