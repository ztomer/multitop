#!/usr/bin/env python3
"""The Android build's deprecations, as a ratchet held by caller.

    android_deprecations.py <gradle log> <ratchet file>
    android_deprecations.py --self-test

Every line of the Gradle log that says "deprecated" is a finding, and each
finding names its CALLER: the first frame of the stack Gradle prints under it
(tools/android_gate.sh runs Gradle with --stacktrace) whose class is not the
platform's own (Gradle, the JDK, Kotlin's or Groovy's runtime, Guava), or the
class the JVM names in the "has been called by" line of the warning's block.
Every finding must be matched by an entry of the ratchet file, and every entry
must match a finding.
An entry is one line, `<substring> @ <caller prefix> | <reason>`: it holds a
finding whose line contains the substring and whose caller is the prefix or
lies under it (`kotlinx.kover` holds `kotlinx.kover.gradle...`, never
`kotlinx.koverage...`). Blank lines and `#` comments are ignored.

Why by caller: one message has many callers. Keyed on the message alone, the
entry "Configuration.setVisible ... | AGP 9.4.1 calls it" also held Kover
0.9.11's four calls, unseen, and would have held AGP calling it again after the
bump that stopped it (MON.GRADLESETVISIBLE, 2026-12-06). A finding with no
caller printed cannot be held: it is fixed, or the log is made to name one.

Why a ratchet and not `org.gradle.warning.mode=fail`: the build's own code can
be held to zero, but a deprecation raised INSIDE a plugin cannot be fixed here.
Failing on it would block every build until a release; ignoring all of them
would hide ours. Holding each one by caller, with its reason, does neither --
and an entry whose deprecation stopped firing (the plugin moved on) fails until
it is deleted, so the held set only shrinks.

Exit 0 when the log and the file agree, 1 when they do not, 2 on bad input.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

# A stack frame as the JVM prints it, tab- or space-indented, the class
# optionally behind a module (`java.base@25/java.lang.Thread.run(...)`).
_FRAME = re.compile(r"^\s+at\s+(?:\S+/)?([\w$.]+)\(")
# The JVM's own deprecation warnings (sun.misc.Unsafe, JDK 24+) print no stack:
# a later line of the same block names the class that made the call. Workers
# (ktlint runs three) print their blocks at once, so on a loaded machine the
# blocks interleave and a header's "called by" line need not be the next one:
# the k-th header of a class is paired with the k-th "called by" line of it.
_JVM_HEADER = re.compile(r"terminally deprecated method in ([\w$.]+) has been called")
_CALLED_BY = re.compile(r"([\w$.]+)::\S+ has been called by ([\w$.]+)")
# Frames of the platform a plugin runs on, never the caller of a deprecation.
PLATFORM = (
    "org.gradle",
    "worker.org.gradle",
    "java",
    "javax",
    "jdk",
    "sun",
    "com.sun",
    "kotlin",
    "groovy",
    "org.codehaus.groovy",
    "org.apache.groovy",
    "com.google.common",
)
NO_CALLER = "(no caller printed)"


def under(name: str, prefix: str) -> bool:
    """`name` is `prefix` or a name inside it (whole dotted components only)."""
    return name == prefix or name.startswith(prefix + ".")


def entries(text: str) -> list[tuple[str, str, str]]:
    out = []
    for raw in text.splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        held, sep, reason = line.partition(" | ")
        if not sep or not held.strip() or not reason.strip():
            msg = f"entry without a reason: {raw!r} (want '<substring> @ <caller> | <reason>')"
            raise ValueError(msg)
        key, at, caller = held.rpartition(" @ ")
        if not at or not key.strip() or not caller.strip():
            msg = f"entry names no caller: {raw!r} (want '<substring> @ <caller> | <reason>')"
            raise ValueError(msg)
        out.append((key.strip(), caller.strip(), reason.strip()))
    return out


def _caller(lines: list[str]) -> str:
    """The caller of the deprecation printed just above `lines`."""
    frames = []
    for line in lines:
        m = _FRAME.match(line)
        if not m:
            break
        frames.append(m.group(1))
    if frames:
        return next((f for f in frames if not any(under(f, p) for p in PLATFORM)), frames[0])
    return NO_CALLER


def findings(log: str) -> list[tuple[str, str]]:
    lines = log.splitlines()
    called_by: dict[str, list[str]] = {}
    for line in lines:
        if m := _CALLED_BY.search(line):
            called_by.setdefault(m.group(1), []).append(m.group(2))
    out = set()
    for i, line in enumerate(lines):
        if "deprecated" not in line.lower() or _FRAME.match(line):
            continue
        if m := _JVM_HEADER.search(line):
            queue = called_by.get(m.group(1), [])
            caller = queue.pop(0) if queue else NO_CALLER
        else:
            caller = _caller(lines[i + 1 :])
        out.add((line.strip(), caller))
    return sorted(out)


def problems(log: str, held: list[tuple[str, str, str]]) -> list[str]:
    found = findings(log)

    def holds(entry: tuple[str, str, str], finding: tuple[str, str]) -> bool:
        return entry[0] in finding[0] and finding[1] != NO_CALLER and under(finding[1], entry[1])

    out = [
        f"new deprecation (fix it, or hold it with a reason): {m} @ {c}"
        for m, c in found
        if not any(holds(e, (m, c)) for e in held)
    ]
    out += [
        f"stale entry, no longer printed -- delete it: {e[0]} @ {e[1]}"
        for e in held
        if not any(holds(e, f) for f in found)
    ]
    return out


def self_test() -> int:
    held = [("setVisible", "kotlinx.kover", "Kover 0.9.11")]
    msg = "The Configuration.setVisible(boolean) method has been deprecated.\n"
    kover = msg + "\tat org.gradle.X.setVisible(X.java:1)\n\tat kotlinx.kover.Y.z(Y.kt:1)\n"
    agp = msg + "\tat org.gradle.X.setVisible(X.java:1)\n\tat com.android.build.Y.z(Y.kt:1)\n"
    if problems(kover, held):
        print("self-test: a held deprecation was reported", file=sys.stderr)
        return 1
    if not problems(kover + agp, held):
        print("self-test: a held message from an unheld caller was NOT reported", file=sys.stderr)
        return 1
    if not problems("BUILD SUCCESSFUL\n", held):
        print("self-test: a stale entry was NOT reported", file=sys.stderr)
        return 1
    for bad in ("setVisible | AGP\n", "setVisible @ kotlinx.kover\n"):
        try:
            entries(bad)
        except ValueError:
            continue
        print(f"self-test: an entry without a caller or reason was accepted: {bad!r}", file=sys.stderr)
        return 1
    return 0


def main(argv: list[str]) -> int:
    if argv[1:] == ["--self-test"]:
        return self_test()
    if len(argv) != 3:
        print(__doc__, file=sys.stderr)
        return 2
    try:
        held = entries(Path(argv[2]).read_text(encoding="utf-8"))
    except (OSError, ValueError) as e:
        print(f"android_deprecations: {e}", file=sys.stderr)
        return 2
    found = problems(Path(argv[1]).read_text(encoding="utf-8", errors="replace"), held)
    for p in found:
        print(f"  {p}", file=sys.stderr)
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
