"""tools/fuzz_check.sh builds every fuzz target in ONE cargo run, and still names a broken one.

The ASan build was one `cargo +nightly fuzz build <target>` per target, seven cargo runs in a
row: each re-resolved the graph, re-checked every fingerprint and linked its binary alone, so the
step cost 175-467 s of the monitor push gate (CIP.MONITOR.REGRESS, goh budget 2026-12-03). One
`cargo fuzz build` with no target builds them all, compiling and linking in parallel. A red build
must still say WHICH target broke, so only then does the gate fall back to one run per target.

A stub `cargo` on PATH stands in for the toolchain: it records each call and fails the builds
FUZZ_STUB_BROKEN names, so the test needs no nightly and builds nothing.
"""

import os
import shutil
import stat
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
GATE = ROOT / "tools" / "fuzz_check.sh"
BASH = shutil.which("bash") or "/bin/bash"
TARGETS = sorted(p.stem for p in (ROOT / "fuzz" / "fuzz_targets").glob("*.rs"))

STUB = """#!/usr/bin/env bash
args="$*"
printf '%s\\n' "$args" >>"$FUZZ_STUB_LOG"
case "$args" in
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


def _run(tmp_path: Path, broken: str = "") -> tuple[subprocess.CompletedProcess, list[str]]:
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
    }
    proc = subprocess.run(  # noqa: S603
        [BASH, str(GATE)],
        cwd=ROOT,
        env=env,
        capture_output=True,
        text=True,
        stdin=subprocess.DEVNULL,
        timeout=60,
        check=False,
    )
    calls = log.read_text().splitlines() if log.exists() else []
    return proc, [c for c in calls if "fuzz build" in c]


def test_every_target_builds_in_one_cargo_run(tmp_path):
    proc, builds = _run(tmp_path)
    assert proc.returncode == 0, proc.stdout + proc.stderr  # noqa: S101
    assert len(TARGETS) > 1, "the fuzz crate lost its targets"  # noqa: S101
    assert len(builds) == 1, f"one cargo run builds them all, got {len(builds)}: {builds}"  # noqa: S101
    assert builds[0].rstrip().endswith("fuzz build"), f"the one run names no target: {builds[0]!r}"  # noqa: S101


def test_a_broken_target_is_named(tmp_path):
    broken = TARGETS[-1]
    proc, builds = _run(tmp_path, broken)
    out = proc.stdout + proc.stderr
    assert proc.returncode != 0, out  # noqa: S101
    assert f"fuzz target {broken} does not build" in out  # noqa: S101
    assert any(b.endswith(f"fuzz build {broken}") for b in builds), builds  # noqa: S101
