"""goh's house TUI for the Python tools here, found through GOH_DIR in this one place.

A tool imports its marks (`info`, `ok`, `err`) and its counting helper (`counted`) from here, so no
tool draws its own mark or hedges a plural.
"""

from __future__ import annotations

import os
import sys
from pathlib import Path

sys.path.insert(0, os.environ.get("GOH_DIR") or os.environ.get("GOH") or str(Path.home() / ".local/share/goh/root"))
from tui.lib import counted, err, info, ok

__all__ = ["counted", "err", "info", "ok"]
