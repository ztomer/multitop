"""tools/fuzz_check.sh builds every fuzz target in ONE cargo run, and still names a broken one.

The ASan build was one `cargo +nightly fuzz build <target>` per target, seven cargo runs in a
row: each re-resolved the graph, re-checked every fingerprint and linked its binary alone, so the
step cost 175-467 s of the monitor push gate (CIP.MONITOR.REGRESS, goh budget 2026-12-03). One
`cargo fuzz build` with no target builds them all, compiling and linking in parallel. A red build
must still say WHICH target broke, so only then does the gate fall back to one run per target.

The gate runs its two layers as two steps (MON.FUZZBUILDSCOPE): `check` on every push, `build`
only when a manifest, the lock, the toolchain or fuzz/ moved. A build that cannot run here is never
a pass: it fails, or says NOT APPLICABLE (78) on a hosted runner.

A stub `cargo` on PATH stands in for the toolchain: it records each call and fails the builds
FUZZ_STUB_BROKEN names (`cargo-fuzz` itself: not installed), so the test needs no nightly and builds nothing.
"""

import os
import shutil
import stat
import subprocess
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[1]
GATE = ROOT / "tools" / "fuzz_check.sh"
BASH = shutil.which("bash") or "/bin/bash"
NOT_APPLICABLE = 78  # goh's lib/not_applicable.py, accepted by its local_ci on a hosted run only
TARGETS = sorted(p.stem for p in (ROOT / "fuzz" / "fuzz_targets").glob("*.rs"))

STUB = """#!/usr/bin/env bash
args="$*"
printf '%s\\n' "$args" >>"$FUZZ_STUB_LOG"
case "$args" in
    *"fuzz --version"*) [ "$FUZZ_STUB_BROKEN" != cargo-fuzz ] || exit 101 ;;
    *"fuzz build"*)
        want="${args##*fuzz build}"; want="${want# }"
        for b in $FUZZ_STUB_BROKEN; do
            [ -z "$want" ] || [ "$want" = "$b" ] && exit 101
        done ;;
esac
exit 0
"""


def _goh() -> str:
    for candidate in (os.environ.get("GOH_DIR"), Path.home() / ".local" / "share" / "goh" / "root"):
        if candidate and (Path(candidate) / "tui" / "lib.sh").is_file():
            return str(candidate)
    raise AssertionError("no gates_of_heck checkout (GOH_DIR) -- the gate sources its tui/lib.sh")  # noqa: TRY003


def _calls(
    tmp_path: Path, *args: str, broken: str = "", hosted: str = ""
) -> tuple[subprocess.CompletedProcess, list[str]]:
    bin_dir = tmp_path / "bin"
    bin_dir.mkdir()
    cargo = bin_dir / "cargo"
    cargo.write_text(STUB)
    cargo.chmod(cargo.stat().st_mode | stat.S_IXUSR)
    log = tmp_path / "calls"
    env = {
        **os.environ,
        "PATH": f"{bin_dir}{os.pathsep}{os.environ['PATH']}",
        "GOH_DIR": _goh(),
        "NO_COLOR": "1",
        "FUZZ_STUB_LOG": str(log),
        "FUZZ_STUB_BROKEN": broken,
        "GITHUB_ACTIONS": hosted,
    }
    proc = subprocess.run(  # noqa: S603
        [BASH, str(GATE), *args],
        cwd=ROOT,
        env=env,
        capture_output=True,
        text=True,
        stdin=subprocess.DEVNULL,
        timeout=60,
        check=False,
    )
    return proc, log.read_text().splitlines() if log.exists() else []


def _checks(calls: list[str]) -> list[str]:
    return [c for c in calls if c.startswith("check ")]


def _builds(calls: list[str]) -> list[str]:
    return [c for c in calls if "fuzz build" in c]


def test_every_target_builds_in_one_cargo_run(tmp_path):
    proc, calls = _calls(tmp_path)
    builds = _builds(calls)
    assert proc.returncode == 0, proc.stdout + proc.stderr  # noqa: S101
    assert len(TARGETS) > 1, "the fuzz crate lost its targets"  # noqa: S101
    assert len(builds) == 1, f"one cargo run builds them all, got {len(builds)}: {builds}"  # noqa: S101
    assert builds[0].rstrip().endswith("fuzz build"), f"the one run names no target: {builds[0]!r}"  # noqa: S101
    assert len(_checks(calls)) == 1, f"no argument runs both layers: {calls}"  # noqa: S101


def test_a_broken_target_is_named(tmp_path):
    broken = TARGETS[-1]
    proc, calls = _calls(tmp_path, "build", broken=broken)
    builds = _builds(calls)
    out = proc.stdout + proc.stderr
    assert proc.returncode != 0, out  # noqa: S101
    assert f"fuzz target {broken} does not build" in out  # noqa: S101
    assert any(b.endswith(f"fuzz build {broken}") for b in builds), builds  # noqa: S101


def test_check_never_reaches_for_nightly(tmp_path):
    proc, calls = _calls(tmp_path, "check")
    assert proc.returncode == 0, proc.stdout + proc.stderr  # noqa: S101
    assert calls == _checks(calls), f"check is the stable compile alone: {calls}"  # noqa: S101
    assert len(calls) == 1, calls  # noqa: S101
    assert "--locked" in calls[0], calls  # noqa: S101


def test_build_never_repeats_the_check(tmp_path):
    proc, calls = _calls(tmp_path, "build")
    assert proc.returncode == 0, proc.stdout + proc.stderr  # noqa: S101
    assert not _checks(calls), f"the check is its own step: {calls}"  # noqa: S101
    assert len(_builds(calls)) == 1, calls  # noqa: S101


@pytest.mark.parametrize("args", [("biuld",), ("check", "build")])
def test_an_unknown_argument_runs_nothing_and_fails(tmp_path, args):
    proc, calls = _calls(tmp_path, *args)
    assert proc.returncode != 0, proc.stdout + proc.stderr  # noqa: S101
    assert not calls, calls  # noqa: S101


@pytest.mark.parametrize(("hosted", "code"), [("", 1), ("true", NOT_APPLICABLE)])
def test_a_build_step_without_cargo_fuzz_is_never_a_pass(tmp_path, hosted, code):
    proc, calls = _calls(tmp_path, "build", broken="cargo-fuzz", hosted=hosted)
    assert proc.returncode == code, proc.stdout + proc.stderr  # noqa: S101
    assert not _builds(calls), calls  # noqa: S101
