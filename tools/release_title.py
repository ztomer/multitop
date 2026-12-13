#!/usr/bin/env python3
"""release_title.py -- a release's title names what THAT release ships (MON.SHIPTITLEWRONG).

tools/ship_release.sh titled two releases wrong in a row, the same way:

* v0.70.0 came out as "the AVX-512 scalar multiplication advisory". monitor writes a change as a
  `### Kind — headline (ID)` section of prose; goh's cut titles a stanza from its first LIST ITEM,
  and the only list item in that Unreleased was a detail line of an older advisory note.
* v0.70.1, whose Unreleased held no list item at all, came out as a bare `## v0.70.1` and the
  commit `release v0.70.1: release`.

So the title is derived here, from the release's own fragments, and handed to the cut as --title:

* a fragment is a `### Kind — headline (ID)` heading's headline (its trailing `(ID)` dropped), or,
  under a bare `### Kind` heading (or none), each top-level list item's first clause; a list item
  under a headlined section is that section's detail, never a fragment of its own;
* the title is ship's summary when it says something, else the fragments joined with "; ", as
  many as fit TITLE_MAX (at least the first);
* a generic title ("release", "fixes", a bare version ...) is no title: a generic summary gives
  way to the fragments, and a stanza whose heading carries none is refused (`judge`).

    release_title.py derive --file CHANGELOG.md [--summary TEXT]   # prints the title, or exit 1
    release_title.py judge --file CHANGELOG.md --version X.Y.Z     # prints vX's title, or exit 1
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

TITLE_MAX = 90
JOIN = "; "

_H2 = re.compile(r"^##\s+(.*?)\s*$")
_H3 = re.compile(r"^###\s+(.*?)\s*$")
_UNRELEASED = re.compile(r"^\[?unreleased\]?$", re.IGNORECASE)
_HEADLINE = re.compile(r"^\S+\s+(?:—|--|\u2013)\s+(.*)$")
_TRAILING_IDS = re.compile(r"\s*\((?:`?[A-Z][A-Z0-9_]*(?:\.[A-Z0-9_]+)+`?(?:,\s*)?)+\)$")
_CLAUSE_STOP = re.compile(r"\s\(|:\s|\.\s|;\s|\s--\s|\s—\s|\.$")
_DATED = re.compile(r"\s+_\(\d{4}-\d{2}-\d{2}\)_$")
_GENERIC = frozenset(
    {
        "",
        "release",
        "releases",
        "a release",
        "new release",
        "fix",
        "fixes",
        "bug fixes",
        "minor fixes",
        "misc",
        "miscellaneous",
        "update",
        "updates",
        "change",
        "changes",
        "maintenance",
        "wip",
        "bump",
        "version bump",
        "patch",
    }
)
_VERSIONISH = re.compile(r"^(?:release\s+)?v?\d+(?:\.\d+)*$")


def generic(title: str) -> bool:
    """True when TITLE says nothing about a release: empty, a stock word, or only a version."""
    norm = " ".join(re.sub(r"[^\w.\s-]", " ", title.lower()).split()).strip(" .")
    return norm in _GENERIC or bool(_VERSIONISH.match(norm))


def _house_case(text: str) -> str:
    """ "The x" -> "the x"; "ZT.X" and "AGP" keep their case."""
    if text[:2].isalpha() and text[1:2].islower():
        return text[:1].lower() + text[1:]
    return text


def _clause(text: str) -> str:
    m = _CLAUSE_STOP.search(text)
    return (text[: m.start()] if m else text).strip().rstrip(" ,;:")


def unreleased(lines: list[str]) -> list[str]:
    """The body of every Unreleased section, in file order."""
    out: list[str] = []
    inside = False
    for line in lines:
        h2 = _H2.match(line)
        if h2:
            inside = bool(_UNRELEASED.match(h2.group(1)))
            continue
        if inside:
            out.append(line)
    return out


def fragments(body: list[str]) -> list[str]:
    """What the release says it ships, in order, each once."""
    found: list[str] = []
    headlined = False
    for line in body:
        h3 = _H3.match(line)
        if h3:
            m = _HEADLINE.match(h3.group(1))
            headlined = bool(m)
            if m:
                found.append(_TRAILING_IDS.sub("", m.group(1)).strip())
            continue
        if not headlined and line.startswith(("- ", "* ")):
            found.append(_clause(line[2:].strip()))
    out: list[str] = []
    for f in (_house_case(f) for f in found if f):
        if f not in out:
            out.append(f)
    return out


def derive(lines: list[str], summary: str = "") -> tuple[str | None, str]:
    """(title, why there is none). A summary that says something wins; else the fragments."""
    if summary.strip() and not generic(summary):
        return summary.strip(), ""
    frags = fragments(unreleased(lines))
    if not frags:
        return None, "Unreleased names nothing this release ships (no `### Kind — headline` and no list item)"
    if len(frags[0]) > TITLE_MAX:
        return None, f"the first headline runs {len(frags[0])} characters, past {TITLE_MAX}: give goh ship a --summary"
    title = frags[0]
    for f in frags[1:]:
        if len(title) + len(JOIN) + len(f) > TITLE_MAX:
            break
        title += JOIN + f
    return title, ""


def stanza_title(lines: list[str], version: str) -> str | None:
    """The title of `## vVERSION`'s heading ("" when it carries none), None when there is no stanza."""
    for line in lines:
        h2 = _H2.match(line)
        if not h2:
            continue
        m = re.match(rf"^v{re.escape(version)}(?:\s+(?:—|--|\u2013)\s+(.*))?$", _DATED.sub("", h2.group(1)))
        if m:
            return (m.group(1) or "").strip()
    return None


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    d = sub.add_parser("derive")
    d.add_argument("--file", default="CHANGELOG.md")
    d.add_argument("--summary", default="")
    j = sub.add_parser("judge")
    j.add_argument("--file", default="CHANGELOG.md")
    j.add_argument("--version", required=True)
    args = ap.parse_args(argv)
    lines = Path(args.file).read_text(encoding="utf-8").splitlines()
    if args.cmd == "derive":
        title, why = derive(lines, args.summary)
        if title is None:
            print(f"release_title: {why}", file=sys.stderr)
            return 1
        print(title)
        return 0
    version = args.version.removeprefix("v")
    title = stanza_title(lines, version)
    if title is None:
        print(f"release_title: {args.file} has no v{version} stanza", file=sys.stderr)
        return 1
    if generic(title):
        said = f"'{title}', which says nothing" if title else "no title"
        print(f"release_title: v{version}'s stanza heading has {said}: write what it ships", file=sys.stderr)
        return 1
    print(title)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
