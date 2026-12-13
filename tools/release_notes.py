#!/usr/bin/env python3
"""Print a release's GitHub notes: its CHANGELOG stanza, then the Windows disclaimer.

    python3 tools/release_notes.py VERSION CHANGELOG.md

release.sh writes the notes with this. The stanza is the `## vVERSION` section up to the next
`## v`; a version with none gets a one-line title. The disclaimer follows either way (owner
ruling 1027, MON.WINDOWS): the Windows .exe that CI attaches to the release is best effort and
untested, and the release says so whatever its stanza says. tests/test_windows_disclaimer.py.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

WINDOWS_NOTE = (
    "**Windows:** `multitop-windows-x86_64.exe` and `multitop-windows-aarch64.exe` are attached "
    "by CI once their builds finish. "
    "Windows builds are best effort and untested: they build and answer `--version`, and "
    "nobody runs them against a host before a release. They monitor remote Linux hosts over "
    "SSH only; the local machine is not sampled on Windows."
)


def notes(version: str, changelog: str) -> str:
    """The notes for `version` from the text of a CHANGELOG."""
    m = re.search(rf"^## v{re.escape(version)}\b.*?(?=^## v\d|\Z)", changelog, re.MULTILINE | re.DOTALL)
    head = m.group(0).strip() if m else f"multitop {version}"
    return f"{head}\n\n{WINDOWS_NOTE}\n"


def main(argv: list[str]) -> int:
    if len(argv) != len(("VERSION", "CHANGELOG")):
        sys.stderr.write("usage: release_notes.py VERSION CHANGELOG\n")
        return 2
    sys.stdout.write(notes(argv[0], Path(argv[1]).read_text(encoding="utf-8")))
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
