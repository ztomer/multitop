#!/usr/bin/env python3
"""Fail when the INSTALLED `multitop` is not byte-identical to this build.

    python3 tools/installed_freshness.py [--installed PATH]

# Why this exists

Every end-to-end suite in this repo drives a binary. None of them drove
*this* one. On 2026-10-03 the installed `/opt/homebrew/bin/multitop` was
5,412,624 bytes and the working tree's own release build of the same commit was
5,477,232 -- same source, +64,608 bytes, +1.19% -- because `rustup` replaced
the stable toolchain on 2026-10-01, after that binary was built. So the
artifact under test was one the current compiler would not produce, and the
symptom would have been a bug report nobody could reproduce.

**Nothing else in this repo can see that.** The version string matches, because
the source matches. The tests pass, because they test the source. Only the
BYTES differ, and nothing compared them -- which is why this check is here
rather than the fact it reports.

Byte comparison rather than mtime or version: a toolchain change moves the
bytes without moving the version, and an mtime comparison cannot see content at
all.

# What it does, in order

1. `cargo build --release -p multitop`, so CARGO decides whether the build
   tree is current -- not an mtime heuristic that a `touch` defeats. A no-op
   when nothing changed, which is the case on a clean pre-push.

   There is no `--no-build` and there was one for an afternoon, and it is worth
   naming why it went. Comparing whatever is already in the build tree against
   whatever is installed reported GREEN here, byte-identical, sha256
   `48b4b556` -- while `target/release/multitop` was itself the 2026-09-30 build
   that this gate exists to catch, 64,608 bytes short of what the current
   toolchain produces. Two stale artifacts compare equal to each other. A mode
   that can report a success it did not earn is not a mode, it is a hole with a
   flag on it, so it is gone: the build is not optional.
2. Resolves the built binary through `cargo metadata`, because a shared
   `CARGO_TARGET_DIR` relocates it (same reason `install.sh` asks rather than
   assuming `target/`).
3. Resolves the installed binary: `$MULTITOP_INSTALLED`, else the first
   `multitop` on `PATH`, else `$(brew --prefix)/bin/multitop`.
4. Compares sha256 and, on a difference, prints BOTH sizes, BOTH digests and
   both mtimes.
5. On a difference with no recorded skip, INSTALLS this build itself
   (`./install.sh --bin <build> --prefix <its directory>`), says so, and
   passes only if the installed bytes then match -- when the build is the
   commit being pushed and the install is this machine's own: a clean tree
   (untracked files included; goh's push gate runs it in a clean, detached
   export of the pushed commit), the path resolved rather than named, a file
   rather than a symlink (`install_blocker`). Otherwise it
   refuses with the reason and the one command that fixes it. Two pushes on
   2026-12-01 (98073db, e1d054c) each needed a hand `./install.sh` and a second
   push for no other finding (MON.FRESHINSTALLPUSH); a staleness the gate can
   fix by itself is not a finding worth a refused push.

# Skipping, and why a skip has to be written down

A machine deliberately running a pinned older build is a legitimate state --
during a bisect, or while reproducing a report against the released binary --
and a gate that cannot be quiet about its state is a gate people switch off.
So `tools/installed_freshness_allow.json` carries one optional key:

    {"skip": "<why this machine runs a build that is not HEAD's>"}

An empty `{}` (what ships) means no skip. Two properties make it a ratchet
rather than a rug:

* An empty or whitespace-only reason is a hard FAILURE. The escape hatch
  cannot be a bare `{"skip": true}`.
* A skip that is no longer needed FAILS. If the binaries match and an
  allowance exists, the allowance is stale and the gate says to delete it --
  so the file cannot accumulate reasons for states that have passed.

A skip is never installed over: a pinned build stays pinned.

Nothing is ever a silent pass: a missing install, a missing build and an
allowance each print what they are before exiting 0.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from datetime import UTC, datetime
from pathlib import Path
from typing import TYPE_CHECKING

from _house import err, info, ok

if TYPE_CHECKING:
    from collections.abc import Callable

REPO = Path(__file__).resolve().parent.parent
ALLOW = REPO / "tools" / "installed_freshness_allow.json"
BINARY = "multitop"


def digest(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


_SIGN_ID = re.compile(r"codesign[^\n]*--identifier\s+(\S+)")


def install_identifier() -> str | None:
    """The signing identity `install.sh` uses, read out of `install.sh`.

    Read rather than repeated here: a second copy of the identifier is a copy
    that drifts, and a gate comparing against the wrong identity is a gate that
    goes red for a reason nobody can see. The regex skips the prose in the
    comment above the command by requiring `codesign` on the same line.
    """
    try:
        text = (REPO / "install.sh").read_text(encoding="utf-8")
    except OSError:
        return None
    found = _SIGN_ID.findall(text)
    return found[0] if len(found) == 1 else None


def as_installed(built: Path, scratch: Path) -> Path:
    """The bytes `install.sh` puts on disk: a copy of the build, signed as it signs.

    Measured, not assumed (2026-10-05), and the first version of this gate got
    it wrong. Comparing the RAW build against the raw install is not the
    invariant, because they are never the same file:

      * `cp` is byte-exact -- verified, sha256 unchanged across the copy;
      * `codesign -f -s - --identifier com.ztomer.multitop` on that copy
        reproduces the installed file's sha256 EXACTLY, and is idempotent, so
        running `install.sh` twice changes nothing;
      * but a freshly LINKED build carries the LINKER's ad-hoc signature --
        `Identifier=multitop-ec704f75be6b2efb`, `flags=adhoc,linker-signed`,
        CodeDirectory 42840 bytes against the installed 10860. Apple's linker
        signs arm64 binaries itself, so any relink replaces the house identity.

    So a gate comparing raw build bytes is red on arrival forever, which is the
    "gate people `--no-verify` past" outcome, arrived at honestly. The question
    worth asking is whether the installed binary is what `install.sh` would
    produce from this build, and that is what this returns.
    """
    staged = scratch / "as-installed"
    shutil.copy2(built, staged)
    os.chmod(staged, 0o755)
    if shutil.which("codesign"):
        identifier = install_identifier()
        if identifier is None:
            raise SystemExit(
                "installed_freshness: could not read exactly one "
                "`codesign --identifier` out of install.sh. The comparison has to "
                "sign the build the way the installer does, and guessing an "
                "identity would be a gate comparing against the wrong thing."
            )
        # -f as install.sh has it: build.sh signs the release build in place, and
        # without it codesign refuses that one as already signed.
        signed = subprocess.run(
            ["codesign", "-f", "-s", "-", "--identifier", identifier, str(staged)],
            check=False,
            capture_output=True,
            text=True,
            stdin=subprocess.DEVNULL,
        )
        if signed.returncode != 0:
            err(
                f"installed_freshness: codesign could not sign a copy of {built} "
                f"(exit {signed.returncode}), so there is nothing to compare the installed "
                f"binary with: {signed.stderr.strip()}"
            )
            raise SystemExit(1)
    return staged


def when(path: Path) -> str:
    stamp = datetime.fromtimestamp(path.stat().st_mtime, tz=UTC)
    return stamp.strftime("%Y-%m-%d %H:%M:%SZ")


def built_binary() -> Path:
    """The release binary, where cargo actually put it."""
    proc = subprocess.run(
        ["cargo", "metadata", "--format-version", "1"],
        capture_output=True,
        text=True,
        cwd=REPO,
        check=False,
        stdin=subprocess.DEVNULL,
    )
    target = REPO / "target"
    if proc.returncode == 0:
        try:
            named = json.loads(proc.stdout).get("target_directory")
            if named:
                target = Path(named)
        except json.JSONDecodeError:
            pass
    return target / "release" / BINARY


def installed_binary() -> Path | None:
    """Where the machine's `multitop` is, in the order install.sh implies."""
    override = os.environ.get("MULTITOP_INSTALLED")
    if override:
        return Path(override)
    from shutil import which

    on_path = which(BINARY)
    if on_path:
        return Path(on_path)
    # No brew is no brew install, never a crash (a Linux runner has none: multitop run 42926394892).
    if which("brew") is None:
        return None
    brew = subprocess.run(["brew", "--prefix"], capture_output=True, text=True, check=False, stdin=subprocess.DEVNULL)
    if brew.returncode == 0 and brew.stdout.strip():
        candidate = Path(brew.stdout.strip()) / "bin" / BINARY
        if candidate.is_file():
            return candidate
    return None


def allowance() -> str | None:
    """The recorded reason for skipping, or None. An empty reason is a failure."""
    if not ALLOW.is_file():
        return None
    try:
        data = json.loads(ALLOW.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        err(f"installed_freshness: {ALLOW.name} is not valid JSON: {exc}")
        raise SystemExit(1) from exc
    reason = data.get("skip")
    if reason is None:
        return None
    if not isinstance(reason, str) or not reason.strip():
        err(
            f"installed_freshness: {ALLOW.name} has a skip with no reason. The escape "
            "hatch exists for a machine deliberately running a pinned older build, "
            "and a reasonless skip is indistinguishable from the gate being off."
        )
        raise SystemExit(1)
    return reason.strip()


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--installed", default="", help="path to the installed binary")
    args = ap.parse_args()

    built = built_binary()

    # CARGO decides freshness, not an mtime: a touch, a restored cache or a
    # half-finished build all defeat an mtime comparison, and this gate is about
    # the bytes, so the bytes had better come from a build cargo believes in.
    # There is deliberately no way to skip this -- see the module docstring.
    proc = subprocess.run(
        ["cargo", "build", "--release", "-p", BINARY],
        cwd=REPO,
        capture_output=True,
        text=True,
        check=False,
        stdin=subprocess.DEVNULL,
    )
    if proc.returncode != 0:
        err("installed_freshness: the release build failed")
        print(proc.stderr[-4000:], file=sys.stderr)
        return 1

    if not built.is_file():
        info(
            f"installed_freshness: no build at {built} -- NOT CHECKED. Run ./build.sh "
            "to produce one; this gate compares two binaries and one of them is absent."
        )
        return 0

    installed = Path(args.installed) if args.installed else installed_binary()
    if installed is None or not installed.is_file():
        where = args.installed or os.environ.get("MULTITOP_INSTALLED") or "$PATH, brew --prefix"
        info(
            f"installed_freshness: nothing installed (looked at {where}) -- NOT CHECKED. "
            "A machine that does not install this build has nothing to be stale about."
        )
        return 0

    reason = allowance()
    blocker = install_blocker(installed, overridden=bool(args.installed or os.environ.get("MULTITOP_INSTALLED")))
    # The staged copy is deleted with the scratch directory, so the verdict is
    # reached inside the block.
    with tempfile.TemporaryDirectory() as scratch:
        return settle(
            as_installed(built, Path(scratch)),
            installed,
            reason=reason,
            blocker=blocker,
            install=lambda: run_install(built, installed),
        )


def install_command(built: Path, installed: Path) -> list[str]:
    """`install.sh` on the build already made, into the directory it is installed in.

    `--bin` because cargo has just built it (a second build would be a second
    chance to differ from what was judged); `--prefix` is install.sh's BIN
    directory, which it writes `multitop` into. install.sh stays the one
    installer: stage, `codesign -f --identifier`, rename.
    """
    return [str(REPO / "install.sh"), "--bin", str(built), "--prefix", str(installed.parent)]


def run_install(built: Path, installed: Path) -> tuple[int, str]:
    proc = subprocess.run(  # noqa: S603 - our own install.sh, argv built here
        install_command(built, installed),
        cwd=REPO,
        capture_output=True,
        text=True,
        check=False,
        stdin=subprocess.DEVNULL,
    )
    return proc.returncode, (proc.stdout + proc.stderr).strip()


def _git(*argv: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(  # noqa: S603 - fixed git argv
        ["git", *argv],  # noqa: S607 - git from PATH, as every gate here runs it
        cwd=REPO,
        capture_output=True,
        text=True,
        check=False,
        stdin=subprocess.DEVNULL,
    )


def install_blocker(installed: Path, *, overridden: bool) -> str | None:
    """Why this gate may NOT install its build over `installed`, or None when it may.

    It may only when the build is the commit being pushed and `installed` is
    this machine's own install: a clean tree (untracked files too -- cargo
    compiles an untracked `src/bin/*.rs`), the path resolved rather than named
    by `--installed`/`$MULTITOP_INSTALLED`, and a file rather than a package
    manager's symlink, which install.sh would replace with a file.

    A detached HEAD does NOT block it: goh's push gate runs this in a clean,
    detached export of the commit being pushed, and the first version refused
    exactly that (47ebb65's push, 2026-12-01). A bisect that must keep its
    build records a skip in the allow file, which is never installed over.
    """
    status = None if overridden or installed.is_symlink() else _git("status", "--porcelain")
    checks = (
        (overridden, "the installed path was named by --installed or $MULTITOP_INSTALLED, not resolved"),
        (
            installed.is_symlink(),
            f"{installed} is a symlink (a package manager's install), which install.sh would replace",
        ),
        (installed.name != BINARY, f"{installed} is not named {BINARY}, the name install.sh writes"),
        (
            status is not None and status.returncode != 0,
            f"git status failed, so the tree cannot be shown clean: {status and status.stderr.strip()}",
        ),
        (
            status is not None and bool(status.stdout.strip()),
            "the tree has uncommitted or untracked changes, so this build is not the commit being pushed",
        ),
    )
    return next((why for blocked, why in checks if blocked), None)


def settle(
    expected: Path,
    installed: Path,
    *,
    reason: str | None,
    blocker: str | None,
    install: Callable[[], tuple[int, str]],
) -> int:
    """The verdict on `installed` against `expected`, this build signed as install.sh signs.

    A stale install with nothing recorded and nothing blocking is installed
    here, said so, and re-digested (MON.FRESHINSTALLPUSH): two pushes on
    2026-12-01 each needed a hand ./install.sh for no other finding. A pinned
    older build recorded in the allow file is never overwritten.
    """
    expected_sum = digest(expected)
    if digest(installed) == expected_sum:
        if reason:
            err(
                f"installed_freshness: {ALLOW.name} allows a stale install, and the "
                "installed binary now MATCHES the build. The allowance is stale: "
                f"delete the `skip` key from {ALLOW.name}."
            )
            return 1
        ok(
            f"installed {installed} is exactly what ./install.sh would put there "
            f"(sha256 {expected_sum[:12]}, {installed.stat().st_size} bytes)"
        )
        return 0

    detail = (
        f"  installed {installed}  {installed.stat().st_size} bytes  "
        f"sha256 {digest(installed)[:12]}  built {when(installed)}\n"
        f"  this build as installed  {expected.stat().st_size} bytes  "
        f"sha256 {expected_sum[:12]}  (built {when(expected)}, signed as install.sh signs)"
    )
    if reason:
        info(
            f"installed_freshness: SKIPPED with a stated reason -- {reason}\n{detail}\n"
            f"  recorded in {ALLOW.name}; delete its `skip` key when this machine is "
            "back on HEAD's build. Not installed over: a pinned build stays pinned."
        )
        return 0
    if blocker is None:
        return install_stale(expected_sum, installed, install, detail)

    err(
        "installed_freshness: the installed binary is NOT this build.\n"
        f"{detail}\n"
        "\n"
        "  Same version string, different bytes: the usual cause is a toolchain\n"
        "  change since the install, which moves the bytes without moving the\n"
        "  version. Every end-to-end suite drives one of these two binaries.\n"
        f"\n  Not installed automatically: {blocker}.\n"
        "  Fix: ./install.sh (a machine deliberately running a pinned older build\n"
        f"  records why in {ALLOW.relative_to(REPO)} instead)."
    )
    return 1


def install_stale(expected_sum: str, installed: Path, install: Callable[[], tuple[int, str]], detail: str) -> int:
    """Install this build over a stale `installed`, then pass only on matching bytes."""
    info(
        "installed_freshness: the installed binary is stale and the tree is clean, so this "
        f"gate installs the build being pushed (./install.sh --bin, into {installed.parent})\n{detail}"
    )
    code, output = install()
    if code != 0:
        err(f"installed_freshness: ./install.sh failed (exit {code}):\n{output[-4000:]}")
        return 1
    if digest(installed) != expected_sum:
        err(
            f"installed_freshness: ./install.sh ran, and {installed} is still not this "
            "build's bytes (another install raced it, or install.sh no longer signs as "
            "this gate stages)."
        )
        return 1
    ok(f"installed_freshness: installed this build at {installed} (sha256 {expected_sum[:12]})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
