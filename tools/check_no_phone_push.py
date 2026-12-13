#!/usr/bin/env python3
"""Fail if the retired phone push feature is mentioned anywhere but CHANGELOG.md.

multitop once pushed alerts to the phone: Web Push through the
fleet's push distributor, with a Google fallback that was never configured. The
owner retired it whole (rulings 1009 and 1010, 2026-12-13, item
MON.PUSHRETIRE): the Rust push module, the --serve alert watcher, its HTTP
routes and config files, the Android push package, its connector and Google
dependencies. Mac desktop notifications stay.

A removal that leaves a doc line, a config key, a manifest entry or a dead
dependency behind reads as a feature that still exists. This checker keeps the
removal whole: every tracked file except CHANGELOG.md (which keeps the history)
is searched, case-insensitively, for the feature's names.

The names are assembled from fragments below so this file does not match itself.

Run with --self-test to check the checker.
"""

from __future__ import annotations

import re
import shutil
import subprocess
import sys

# git by absolute path, resolved once.
GIT = shutil.which("git") or "/usr/bin/git"

# The one file allowed to remember the feature: release history.
HISTORY = "CHANGELOG.md"

TERMS = tuple(
    "".join(parts)
    for parts in (
        ("unified", "push"),
        ("nt", "fy"),
        ("f", "cm"),
        ("fire", "base"),
        ("push-", "distributor"),
        ("push-", "registrations"),
        ("/api/", "push"),
    )
)
PATTERN = re.compile("|".join(re.escape(t) for t in TERMS), re.IGNORECASE)


def offenders(files: list[tuple[str, str]]) -> list[tuple[str, int, str]]:
    """(path, line number, line) for every mention outside the history file."""
    hits: list[tuple[str, int, str]] = []
    for path, text in files:
        if path == HISTORY:
            continue
        for lineno, line in enumerate(text.splitlines(), 1):
            if PATTERN.search(line):
                hits.append((path, lineno, line.strip()))
    return hits


def tracked_files() -> list[tuple[str, str]]:
    """Every file in the index, read from the index: what a commit would carry."""
    # `git ls-files` names the indexed blobs and one `git cat-file --batch`
    # reads them all; the index is the subject of this check.
    listing = subprocess.run(  # noqa: S603 - fixed git argv
        [GIT, "ls-files", "-z", "-s"], capture_output=True, check=True, stdin=subprocess.DEVNULL
    ).stdout
    entries: list[tuple[str, str]] = []
    for raw in listing.split(b"\0"):
        if not raw:
            continue
        meta, path = raw.split(b"\t", 1)
        mode, sha, _stage = meta.split()
        if mode == b"160000":  # a submodule: no blob here
            continue
        entries.append((sha.decode(), path.decode("utf-8")))
    batch = subprocess.run(  # noqa: S603 - fixed git argv
        [GIT, "cat-file", "--batch"],
        input="".join(f"{sha}\n" for sha, _ in entries).encode(),
        capture_output=True,
        check=True,
    ).stdout
    files: list[tuple[str, str]] = []
    pos = 0
    for _sha, path in entries:
        header_end = batch.index(b"\n", pos)
        size = int(batch[pos:header_end].split()[2])
        data = batch[header_end + 1 : header_end + 1 + size]
        pos = header_end + 1 + size + 1
        if b"\0" not in data:
            files.append((path, data.decode("utf-8", errors="replace")))
    return files


def self_test() -> int:
    planted = [
        ("README.md", "Alerts reach the phone over " + "N" + "TFY."),
        ("android/app/build.gradle.kts", 'implementation("org.unified' + 'push:connector")'),
        ("crates/multitop/src/server.rs", '"/api/' + 'push/register" => {}'),
    ]
    if len(offenders(planted)) != len(planted):
        print("self-test FAILED: a planted mention was not detected")
        return 1
    clean = [
        (HISTORY, "- Removed: phone push over " + "nt" + "fy and F" + "CM."),
        ("crates/multitop/src/notify.rs", "fn desktop_notify(title: &str) {}"),
    ]
    if offenders(clean):
        print("self-test FAILED: the history file or a desktop notification was reported")
        return 1
    if verdict([("README.md", "multitop")]) != 1:
        print("self-test FAILED: an index without the crate and the app passed")
        return 1
    print("self-test ok")
    return 0


# Where the feature lived: an index without them is not this repo's tree, and
# a scan of it would pass on nothing.
SUBJECTS = ("crates/multitop/src/main.rs", "android/app/build.gradle.kts")


def verdict(files: list[tuple[str, str]]) -> int:
    """Exit code over `files`; an index missing the crate or the app is refused, never clean."""
    read = {path for path, _ in files}
    missing = [s for s in SUBJECTS if s not in read]
    if missing:
        print(f"the index holds no {', '.join(missing)}: refusing, a scan without its subject passes nothing")
        return 1
    hits = offenders(files)
    for path, lineno, line in hits:
        print(f"{path}:{lineno}: {line}")
    if hits:
        print(f"mentions of the retired phone push feature outside {HISTORY}: {len(hits)}")
        return 1
    print("no phone push mention outside " + HISTORY)
    return 0


def main() -> int:
    if "--self-test" in sys.argv[1:]:
        return self_test()
    return verdict(tracked_files())


if __name__ == "__main__":
    sys.exit(main())
