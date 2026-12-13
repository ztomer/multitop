#!/usr/bin/env python3
"""Read Android lint's XML report for the findings a third party's release causes (MON.ANDROIDLINTNEWER).

android/lint_upstream_ids.txt names the lint ids whose verdict moves when someone else publishes a
release; android/app/build.gradle.kts sets exactly those `informational`, so a new upstream release no
longer turns the push red (it blocked v0.70.0). This reads the report lint wrote and:

* push (default): prints each upstream finding as a warning, exit 0; exit 1 on any finding whose id
  is NOT on the list, at any severity, and on a listed id whose message is not a newer-release notice
  (the list lowers version notices, nothing else);
* --strict (the upgrade lane's step, tools/android_lint_upstream.sh): exit 1 naming every upstream
  finding, so the upgrade window takes the newer release.

A missing or unreadable report is exit 1, never "nothing found".

    android_lint_upstream.py --report android/app/build/reports/lint-results-debug.xml [--strict]
"""

from __future__ import annotations

import argparse
import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
IDS = ROOT / "android" / "lint_upstream_ids.txt"
NEWER = re.compile(r"^A newer version of \S+ than \S+ is available: \S+$")


def upstream_ids(path: Path = IDS) -> set[str]:
    """The ids on the list: the first word of every line that is not blank or a # comment."""
    out = set()
    for raw in path.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if line and not line.startswith("#"):
            out.add(line.split()[0])
    return out


def _say(mark: str, text: str) -> None:
    print(f"{mark} {text}", file=sys.stderr)


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    ap.add_argument("--report", required=True)
    ap.add_argument("--strict", action="store_true")
    args = ap.parse_args(argv)
    try:
        root = ET.parse(args.report).getroot()  # noqa: S314 -- lint's own report
    except (OSError, ET.ParseError) as e:
        _say("✗", f"no lint report to read at {args.report} ({e}): lint did not run, or wrote elsewhere")
        return 1
    if root.tag != "issues":
        _say("✗", f"{args.report} is no lint report (root <{root.tag}>)")
        return 1
    listed = upstream_ids()
    newer: list[str] = []
    wrong: list[str] = []
    for issue in root.iter("issue"):
        iid, msg, sev = issue.get("id", ""), issue.get("message", ""), issue.get("severity", "")
        loc = issue.find("location")
        where = f"{loc.get('file', '?')}:{loc.get('line', '?')}" if loc is not None else "?"
        if iid in listed and NEWER.match(msg):
            newer.append(f"{iid}: {msg} ({where})")
        elif iid in listed:
            wrong.append(f"{iid} ({sev}) is on the upstream list but says something else: {msg} ({where})")
        else:
            wrong.append(f"{iid} ({sev}) is no upstream-release notice: {msg} ({where})")
    for w in wrong:
        _say("✗", w)
    for n in newer:
        _say("✗" if args.strict else "⚠", f"newer release: {n}")
    if newer and not args.strict:
        _say("→", "the upgrade window takes these (.gatesrc GOH_UPGRADE_STEPS: tools/android_lint_upstream.sh)")
    return 1 if wrong or (args.strict and newer) else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
