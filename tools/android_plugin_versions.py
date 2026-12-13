#!/usr/bin/env python3
"""Every Gradle plugin the Android build resolves is the newest stable release (MON.GRADLEPLUGINVERS).

Android lint checks AGP, Gradle and libraries, never the other plugins (a ktlint plugin planted at
14.1.0 went unreported), so the upgrade window's step (tools/android_lint_upstream.sh) runs this too.

The plugins are read from android/buildscript-gradle.lockfile, Gradle's own record of the plugin
classpath (root build.gradle.kts locks it), not from the build file's text: a `kotlin("...")`
shorthand, a catalog alias or a resolution override all land there as a marker line
`ID:ID.gradle.plugin:VERSION=classpath`. A lock acts as `strictly`, so a build file declaring
another version than the lock resolves the LOCKED one without a word: every literal
`id("ID") version "V"` in android/*.gradle.kts must equal its marker.

Each marker's maven-metadata.xml is read from Google Maven, Maven Central and the Gradle Plugin
Portal (settings.gradle.kts's order), the versions of every repository answering merged. A 404 is
"not published here"; any other failure, an unparseable answer, or a plugin no repository lists
refuses: nothing is judged clean unasked. Stable means digits and dots only, so an alpha, RC,
canary or `-Beta1` in any case is never the newest; a declared pre-release is stale once a stable
release of its own number or later exists.

    android_plugin_versions.py [--android DIR]    # 0 every plugin newest; 1 named findings
"""

from __future__ import annotations

import argparse
import http
import os
import re
import sys
import urllib.error
import urllib.request
import xml.etree.ElementTree as ET
from collections.abc import Callable
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, os.environ.get("GOH_DIR") or os.environ.get("GOH") or str(Path.home() / ".local/share/goh/root"))
from tui.lib import err  # noqa: E402 -- goh's house TUI, found through GOH_DIR

REPOS = (
    "https://dl.google.com/android/maven2",
    "https://repo1.maven.org/maven2",
    "https://plugins.gradle.org/m2",
)
LOCK = "buildscript-gradle.lockfile"
MARKER = re.compile(r"^([^:#\s]+):\1\.gradle\.plugin:([^=\s]+)=", re.MULTILINE)
DECLARED = re.compile(r'^\s*id\("([^"]+)"\)\s+version\s+"([^"]+)"', re.MULTILINE)
STABLE = re.compile(r"^\d+(?:\.\d+)*$")
NUMERIC = re.compile(r"^\d+(?:\.\d+)*")

Fetch = Callable[[str], tuple[int, str]]


class Refused(Exception):
    """Nothing can be judged: say why, exit 1."""


def http_fetch(url: str) -> tuple[int, str]:
    try:
        with urllib.request.urlopen(url, timeout=20) as r:  # noqa: S310 -- fixed https registries
            return r.status, r.read().decode("utf-8")
    except urllib.error.HTTPError as e:
        return e.code, ""
    except (urllib.error.URLError, TimeoutError, OSError) as e:
        why = f"cannot reach {url}: {e}"
        raise Refused(why) from e


def key(version: str) -> tuple[int, ...]:
    """The numeric part, trailing zeros dropped so 1.9 and 1.9.0 compare equal."""
    m = NUMERIC.match(version)
    parts = [int(p) for p in m.group(0).split(".")] if m else [0]
    while len(parts) > 1 and parts[-1] == 0:
        parts.pop()
    return tuple(parts)


def stale(declared: str, newest: str) -> bool:
    if STABLE.match(declared):
        return key(newest) > key(declared)
    return key(newest) >= key(declared)  # a pre-release is behind its own release


def published(plugin: str, fetch: Fetch) -> list[str]:
    path = f"{plugin.replace('.', '/')}/{plugin}.gradle.plugin/maven-metadata.xml"
    versions: list[str] = []
    for repo in REPOS:
        url = f"{repo}/{path}"
        status, body = fetch(url)
        if status == http.HTTPStatus.NOT_FOUND:
            continue
        if status != http.HTTPStatus.OK:
            why = f"{url} answered HTTP {status}"
            raise Refused(why)
        try:
            root = ET.fromstring(body)  # noqa: S314 -- a registry's metadata, read for <version> text only
        except ET.ParseError as e:
            why = f"{url} is no maven metadata ({e})"
            raise Refused(why) from e
        if root.findtext("artifactId") != f"{plugin}.gradle.plugin":
            why = f"{url} is metadata for {root.findtext('artifactId')!r}, not {plugin}"
            raise Refused(why)
        versions += [v.text.strip() for v in root.iter("version") if v.text]
    if not versions:
        why = f"no repository publishes {plugin} (Google Maven, Maven Central, the Plugin Portal)"
        raise Refused(why)
    return versions


def findings(android: Path, fetch: Fetch) -> list[str]:
    lock = android / LOCK
    try:
        locked = dict(MARKER.findall(lock.read_text(encoding="utf-8")))
    except OSError as e:
        why = f"no plugin lock at {lock} ({e}): run ./gradlew buildEnvironment --write-locks"
        raise Refused(why) from e
    if not locked:
        why = f"{lock} names no plugin marker: the plugin classpath is not locked"
        raise Refused(why)
    out: list[str] = []
    for build in sorted(android.glob("*.gradle.kts")) + sorted(android.glob("*/*.gradle.kts")):
        for plugin, version in DECLARED.findall(build.read_text(encoding="utf-8")):
            if plugin not in locked:
                out.append(f"{build.name}: {plugin} {version} is declared but {LOCK} does not lock it")
            elif locked[plugin] != version:
                out.append(f"{build.name}: {plugin} is declared {version} but {LOCK} resolves {locked[plugin]}")
    for plugin, version in sorted(locked.items()):
        if version not in (versions := published(plugin, fetch)):
            out.append(f"{plugin} {version} is locked but no repository lists that version")
            continue
        stable = [v for v in versions if STABLE.match(v)]
        newest = max(stable, key=key) if stable else None
        if newest and stale(version, newest):
            out.append(f"{plugin} {version}: the newest stable release is {newest}")
    return out


def main(argv: list[str], fetch: Fetch = http_fetch) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    ap.add_argument("--android", default=str(ROOT / "android"))
    args = ap.parse_args(argv)
    try:
        found = findings(Path(args.android), fetch)
    except Refused as e:
        err(f"{e}: nothing is judged")
        return 1
    for f in found:
        err(f)
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
