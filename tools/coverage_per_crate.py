#!/usr/bin/env python3
"""Judge each crate's line coverage against its floor, not only the workspace total.

goh's coverage gate (gates/coverage_gate.sh, run by tools/coverage_check.sh) judges the
workspace total against the uniform floor, and a crate on its own only when
tools/coverage_floors.json lowers it. With that file lowering none, a crate could slide under
the floor inside a passing total and nothing said so (MON.COVPERCRATE, 2026-12-02: agent at
94.99% beside a 95.09% total). This reads the per-crate counts the gate writes (goh's
lcov_merge --summary: each crate's covered and coverable lines, after glue, the floor's own
count), prints every crate's percent against its floor, and fails on any under it.

The floor is the uniform one, or the crate's own when coverage_floors.json lowers it; the
percent is rounded to two places and compared as goh compares the total.

Usage:
    python3 tools/coverage_per_crate.py --floor N --summary PATH --floors-json PATH

Exit 1 when a crate is under its floor, 2 when the summary is missing or unreadable.
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

# The crate a file outside crates/ is filed under by goh's crate_of: no crate to judge.
OUTSIDE = "-"


def judge(crates: dict[str, list[int]], floor: float, lowered: dict[str, float]) -> tuple[list[str], list[str]]:
    """Each crate's line, and the crates under their floor, in name order."""
    lines: list[str] = []
    below: list[str] = []
    for name, (covered, total) in sorted(crates.items()):
        if name == OUTSIDE:
            continue
        own = lowered.get(name, floor)
        pct = round(100.0 * covered / total, 2) if total else 100.0
        lines.append(f"[coverage] crate {name}: {pct}% of coverable lines (floor {own:g}%, {covered}/{total} lines)")
        if pct < own:
            below.append(name)
    return lines, below


def lowered_floors(path: Path) -> dict[str, float]:
    """The floors coverage_floors.json sets per crate (goh validates the file itself)."""
    entries = json.loads(path.read_text(encoding="utf-8")).get("crate_floors") or {}
    return {name: float(entry["floor"]) for name, entry in entries.items()}


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--floor", type=float, required=True)
    ap.add_argument("--summary", type=Path, required=True)
    ap.add_argument("--floors-json", type=Path, required=True)
    args = ap.parse_args(argv)
    try:
        crates = json.loads(args.summary.read_text(encoding="utf-8"))["crates"]
    except (OSError, ValueError, KeyError) as exc:
        print(f"[coverage] no per-crate summary at {args.summary}: {exc}", file=sys.stderr)
        return 2
    lines, below = judge(crates, args.floor, lowered_floors(args.floors_json))
    for line in lines:
        print(line)
    if below:
        print(f"[coverage] under the floor: {', '.join(below)}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
