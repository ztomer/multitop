"""The push gate runs its steps several at once, and no two workspace builds overlap.

The gate ran its fourteen steps one after another: 1141 s at load 24.6 on 2026-12-03 for ~580 s
of CPU, so half the wall was steps waiting their turn (CIP.MONITOR.REGRESS). goh's step runner
(gates/local_ci.sh) runs GOH_CI_JOBS steps at once and keeps steps sharing a resource TAG apart.
The steps own four build directories: the workspace's, coverage's (goh's coverage gate builds
into its own), fuzz/'s workspace, and the Android companion's gradle tree. Two cargo runs on the
workspace's directory serialize on its lock anyway, so a [cargo] tag keeps them from parking a
slot on that lock while coverage, fuzz, Android and the docker lint run beside them.

Exempt from the tag: the test steps whose exact string is also release.sh's (and the hook's)
proven-step key -- the tag is part of goh's key, so a tagged step would never reuse the proof a
release or a commit left. tests/test_release_test_set.py holds that list to GOH_CI_STEPS.
"""

from __future__ import annotations

import re
import shutil
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
GATESRC = ROOT / ".gatesrc"
MIN_JOBS = 2

# A step that builds in the WORKSPACE's cargo build directory.
WORKSPACE_CARGO = re.compile(
    r"rust_gate\.sh|\bcargo\s+(?:build|bench|clippy|test|run)\b|bench_check\.py|installed_freshness\.py"
)
# fuzz/ is its own workspace, coverage builds into goh's coverage directory.
OWN_BUILD_DIR = re.compile(r"--manifest-path\s+fuzz/|coverage_check\.sh|fuzz_check\.sh")
# The proven-step keys release.sh shares (tests/test_release_test_set.py's TEST_STEP).
SHARED_KEY = re.compile(r"\bcargo\s+(?:\+\S+\s+)?(?:test|nextest|llvm-cov)\b|coverage_check\.sh")
TAGS = re.compile(r"^\[([^\]]*)\] ")


def _gatesrc(var: str) -> str:
    bash = shutil.which("bash") or "/bin/bash"
    proc = subprocess.run(  # noqa: S603 -- a fixed argv: bash sourcing this repo's .gatesrc
        [bash, "-c", f"set -euo pipefail; source '{GATESRC}'; printf '%s' \"${{{var}:-}}\""],
        capture_output=True,
        text=True,
        stdin=subprocess.DEVNULL,
        check=True,
    )
    return proc.stdout


def _steps() -> list[str]:
    return [t for t in _gatesrc("GOH_CI_STEPS").split(":") if t]


def _tags(step: str) -> set[str]:
    m = TAGS.match(step)
    return set(m.group(1).split(",")) if m else set()


def test_the_gate_runs_steps_at_once() -> None:
    jobs = _gatesrc("GOH_CI_JOBS")
    assert jobs.isdigit(), f"GOH_CI_JOBS is {jobs!r}"  # noqa: S101
    assert int(jobs) >= MIN_JOBS, jobs  # noqa: S101


def test_every_workspace_build_holds_the_cargo_tag() -> None:
    untagged = [
        s
        for s in _steps()
        if WORKSPACE_CARGO.search(s)
        and not OWN_BUILD_DIR.search(s)
        and not SHARED_KEY.search(s)
        and "cargo" not in _tags(s)
    ]
    assert not untagged, f"workspace builds with no [cargo] tag: {untagged}"  # noqa: S101


def test_a_shared_proven_key_carries_no_tag() -> None:
    tagged = [s for s in _steps() if SHARED_KEY.search(s) and _tags(s)]
    assert not tagged, f"a tag changes the proven key release.sh shares: {tagged}"  # noqa: S101


def test_the_longest_independent_step_starts_first() -> None:
    assert "coverage_check.sh" in _steps()[0], _steps()[0]  # noqa: S101
