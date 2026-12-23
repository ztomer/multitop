"""The push gate installs the build it is about to push when staleness is its only finding.

`tools/installed_freshness.py` refuses a push when the installed `multitop` is
not byte-identical to what `./install.sh` would put there from this build. On
2026-12-01 it refused two pushes in a row (98073db, then e1d054c), each fixed
by a hand `./install.sh` and a second push: any commit that moves the binary's
bytes (code, toolchain, lints) met it (MON.FRESHINSTALLPUSH).

So when the tree is clean (the build IS the commit being pushed) and nothing
records a reason to run an older build, the gate installs this build itself,
says so, and passes only if the installed bytes then match. A pinned older
build recorded in `installed_freshness_allow.json` is never overwritten, and a
tree the build does not represent keeps the refusal.

These drive `settle`, the decision, with a planted stale file and an installer
that writes bytes: no cargo build and no real install.
"""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path
from typing import Any

import pytest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))

import installed_freshness as fresh  # noqa: E402

NEW = b"multitop as this build installs it"
OLD = b"multitop as an older build installed it"


class Installer:
    """Writes the new bytes over the planted install, as install.sh would."""

    def __init__(self, installed: Path, *, code: int = 0, writes: bytes = NEW) -> None:
        self.installed = installed
        self.code = code
        self.writes = writes
        self.calls = 0

    def __call__(self) -> tuple[int, str]:
        self.calls += 1
        if self.code == 0:
            self.installed.write_bytes(self.writes)
        return self.code, "install.sh said this"


def _expected(tmp_path: Path) -> Path:
    built = tmp_path / "expected"
    built.write_bytes(NEW)
    return built


def _check(claim: object, why: str) -> None:
    if not claim:
        raise AssertionError(why)


def _planted(tmp_path: Path) -> Path:
    installed = tmp_path / "bin" / "multitop"
    installed.parent.mkdir()
    installed.write_bytes(OLD)
    return installed


def _settle(tmp_path: Path, install: Installer, reason: str | None = None, blocker: str | None = None) -> int:
    return fresh.settle(_expected(tmp_path), install.installed, reason=reason, blocker=blocker, install=install)


def test_a_stale_install_on_a_clean_tree_is_installed_and_the_gate_passes(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    install = Installer(_planted(tmp_path))
    seen = (_settle(tmp_path, install), install.calls, install.installed.read_bytes())
    _check(seen == (0, 1, NEW), f"(exit, installs, bytes) {seen}, wanted a pass after one install of the new bytes")
    _check("installs the build being pushed" in capsys.readouterr().out, "the gate did not say it installed")


def test_an_allow_listed_pinned_build_is_never_overwritten(tmp_path: Path) -> None:
    install = Installer(_planted(tmp_path))
    seen = (_settle(tmp_path, install, reason="bisecting a report against v0.67.0"), install.calls)
    _check(seen == (0, 0), f"(exit, installs) {seen}, wanted the recorded skip and no install")
    _check(install.installed.read_bytes() == OLD, "the pinned build was overwritten")


def test_a_tree_the_build_does_not_represent_keeps_the_refusal(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    install = Installer(_planted(tmp_path))
    seen = (_settle(tmp_path, install, blocker="the tree has uncommitted changes"), install.calls)
    _check(seen == (1, 0), f"(exit, installs) {seen}, wanted a refusal and no install")
    _check("the tree has uncommitted changes" in capsys.readouterr().err, "the refusal did not name its reason")


@pytest.mark.parametrize(("code", "writes"), [(1, NEW), (0, OLD + b"!")])
def test_an_install_that_fails_or_leaves_other_bytes_fails_the_gate(
    tmp_path: Path, capsys: pytest.CaptureFixture[str], code: int, writes: bytes
) -> None:
    install = Installer(_planted(tmp_path), code=code, writes=writes)
    seen = (_settle(tmp_path, install), install.calls)
    _check(seen == (1, 1), f"(exit, installs) {seen}, wanted a failure after one install")
    _check(not code or "install.sh said this" in capsys.readouterr().err, "install.sh's own output was swallowed")


def test_the_installer_is_install_sh_on_this_build_into_the_installed_directory() -> None:
    built = Path("/build/release/multitop")
    argv = fresh.install_command(built, Path("/prefix/bin/multitop"))
    want = [str(ROOT / "install.sh"), "--bin", str(built), "--prefix", "/prefix/bin"]
    _check(argv == want, f"{argv} != {want}")


def _sign(tmp_path: Path, monkeypatch: pytest.MonkeyPatch, *, refusal: str, unless: str | None = None) -> Path:
    """`as_installed` on a planted build, under a codesign that refuses unless it is given a flag."""
    built = tmp_path / "multitop"
    built.write_bytes(NEW)
    scratch = tmp_path / "scratch"
    scratch.mkdir()

    def codesign(argv: list[str], *, check: bool = False, **_: object) -> subprocess.CompletedProcess[str]:
        code = 0 if unless in argv else 1
        if check and code:
            raise subprocess.CalledProcessError(code, argv, "", refusal)
        return subprocess.CompletedProcess(argv, code, "", refusal if code else "")

    monkeypatch.setattr(fresh.subprocess, "run", codesign)
    monkeypatch.setattr(fresh.shutil, "which", lambda name: f"/usr/bin/{name}")
    return fresh.as_installed(built, scratch)


def test_a_build_that_is_already_signed_is_signed_again_as_install_sh_does(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    # build.sh signs target/release/multitop, and codesign replaces a signature only with -f.
    signed = _sign(tmp_path, monkeypatch, refusal="is already signed", unless="-f")
    _check(signed.read_bytes() == NEW, "the staged copy is not the build")


def test_a_build_codesign_refuses_fails_with_what_codesign_said(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    with pytest.raises(SystemExit) as stop:
        _sign(tmp_path, monkeypatch, refusal="multitop: is already signed")
    _check(stop.value.code == 1, f"exit {stop.value.code}, wanted 1")
    said = capsys.readouterr().err
    _check("could not sign" in said and "is already signed" in said, f"the refusal reads: {said!r}")


def _fake_git(monkeypatch: pytest.MonkeyPatch, *, status: str = "", status_code: int = 0, branch_code: int = 0) -> None:
    def git(*argv: str) -> subprocess.CompletedProcess[str]:
        if argv[0] == "status":
            return subprocess.CompletedProcess(argv, status_code, status, "not a git repository")
        return subprocess.CompletedProcess(argv, branch_code, "", "")

    monkeypatch.setattr(fresh, "_git", git)


@pytest.mark.parametrize(
    ("git", "overridden", "blocked_by"),
    [
        ({}, False, None),
        ({}, True, "--installed"),
        ({"status": " M src/main.rs\n"}, False, "uncommitted or untracked"),
        ({"status": "?? multitop/src/bin/extra.rs\n"}, False, "uncommitted or untracked"),
        ({"status_code": 128}, False, "git status failed"),
        # goh's push gate runs in a clean, DETACHED export of the pushed commit: the one place
        # this install is for (47ebb65's push was refused by a detached-HEAD guard).
        ({"branch_code": 1}, False, None),
    ],
)
def test_only_a_clean_build_over_this_machines_own_install_may_be_installed(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, git: dict[str, Any], overridden: bool, blocked_by: str | None
) -> None:
    _fake_git(monkeypatch, **git)
    blocker = fresh.install_blocker(_planted(tmp_path), overridden=overridden)
    _check((blocker is None) if blocked_by is None else (blocked_by in (blocker or "")), f"{blocker!r} for {git}")


def test_a_package_managers_symlink_is_not_installed_over(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    _fake_git(monkeypatch)
    target = _planted(tmp_path)
    link = tmp_path / "link" / "multitop"
    link.parent.mkdir()
    link.symlink_to(target)
    _check("symlink" in (fresh.install_blocker(link, overridden=False) or ""), "a symlink was installed over")
