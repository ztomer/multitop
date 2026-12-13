"""Each crate is judged against the uniform coverage floor, not only the total (MON.COVPERCRATE).

goh's coverage gate judges the workspace total against the uniform floor, and a crate only when
tools/coverage_floors.json lowers it. With that file empty, a crate sliding under 95 inside a
passing total was not seen. tools/coverage_per_crate.py reads the per-crate counts the gate writes
(goh's lcov_merge --summary) and fails on any crate under its floor; tools/coverage_check.sh runs it
after the gate.
"""

import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SHIM = ROOT / "tools" / "coverage_check.sh"
sys.path.insert(0, str(ROOT / "tools"))

import coverage_per_crate  # noqa: E402 -- tools/ joins sys.path above

FLOOR = 95.0

# A workspace whose total is over 95 (95.45%) while one crate is under it (94.0%).
SLIDING = {"agent": [940, 1000], "multitop": [9560, 10000], "-": [0, 3]}


def _check(ok: object, msg: str) -> None:
    if not ok:
        raise AssertionError(msg)


def test_a_crate_under_the_floor_inside_a_passing_total_fails_by_name() -> None:
    covered = sum(c for c, _ in SLIDING.values())
    total = sum(t for _, t in SLIDING.values())
    _check(100.0 * covered / total > FLOOR, "the fixture's total must pass the uniform floor")
    lines, below = coverage_per_crate.judge(SLIDING, FLOOR, {})
    _check(below == ["agent"], f"below: {below}")
    _check(any("crate agent: 94.0%" in line for line in lines), "\n".join(lines))
    _check(any("crate multitop: 95.6%" in line for line in lines), "every crate's percent is printed")


def test_a_lowered_crate_is_judged_against_its_own_floor() -> None:
    _, below = coverage_per_crate.judge(SLIDING, FLOOR, {"agent": 93.0})
    _check(below == [], f"below: {below}")


def test_the_gate_prints_the_sliding_crate_and_fails(tmp_path: Path) -> None:
    # goh's gate stands in as a pass: the total is over the floor, so only the per-crate judgment
    # can turn this run red. The summary and the empty floors file are the gate's own shapes.
    # It writes the summary where goh's lcov_merge does, at the path the shim names.
    gates = tmp_path / "goh" / "gates"
    gates.mkdir(parents=True)
    stub = """#!/usr/bin/env bash
printf '%s' '{"crates": {"agent": [940, 1000], "multitop": [9560, 10000]}}' >"$MONITOR_COV_SUMMARY"
"""
    (gates / "coverage_gate.sh").write_text(stub)
    (gates / "coverage_gate.sh").chmod(0o755)
    summary = tmp_path / "summary.json"
    floors = tmp_path / "floors.json"
    floors.write_text('{"crate_floors": {}}')
    # spawn-ok(SP3 subject=test_the_gate_prints_the_sliding_crate_and_fails): the coverage shim's exit status
    # and the gate it calls are the subject; one contract test of the shim's failure path
    proc = subprocess.run(  # noqa: S603 -- the repo's own shim, a fixed argv
        ["bash", str(SHIM)],  # noqa: S607 -- bash from PATH, as the gate runner starts it
        cwd=ROOT,
        env={
            **os.environ,
            "GOH_DIR": str(tmp_path / "goh"),
            "MONITOR_COV_SUMMARY": str(summary),
            "MONITOR_COV_FLOORS": str(floors),
        },
        capture_output=True,
        text=True,
        stdin=subprocess.DEVNULL,
        timeout=60,
        check=False,
    )
    out = proc.stdout + proc.stderr
    _check(proc.returncode != 0, out)
    _check("crate agent: 94.0%" in out, out)


# MON.STALELCOV: a failing run must not leave the lcov of an earlier run for the next reader.


def _run_shim(tmp_path: Path, gate_body: str, summary_json: str) -> tuple[subprocess.CompletedProcess[str], Path, Path]:
    """Run the shim over a stub gate; returns the run, the lcov path and the parts dir it reads."""
    gates = tmp_path / "goh" / "gates"
    gates.mkdir(parents=True)
    (gates / "coverage_gate.sh").write_text("#!/usr/bin/env bash\n" + gate_body)
    (gates / "coverage_gate.sh").chmod(0o755)
    floors = tmp_path / "floors.json"
    floors.write_text('{"crate_floors": {}}')
    lcov = tmp_path / "out" / "lcov.info"
    parts = tmp_path / "parts"
    parts.mkdir()
    (tmp_path / "summary-in.json").write_text(summary_json)
    # spawn-ok(SP3 subject=_run_shim): the coverage shim run against a stub gate: its argv and exit code are
    # the contract under test
    proc = subprocess.run(  # noqa: S603 -- the repo's own shim, a fixed argv
        ["bash", str(SHIM)],  # noqa: S607 -- bash from PATH, as the gate runner starts it
        cwd=ROOT,
        env={
            **os.environ,
            "GOH_DIR": str(tmp_path / "goh"),
            "MONITOR_COV_SUMMARY": str(tmp_path / "summary.json"),
            "MONITOR_COV_FLOORS": str(floors),
            "MONITOR_COV_LCOV": str(lcov),
            "MONITOR_COV_PARTS": str(parts),
            "STUB_SUMMARY": str(tmp_path / "summary-in.json"),
        },
        capture_output=True,
        text=True,
        stdin=subprocess.DEVNULL,
        timeout=60,
        check=False,
    )
    return proc, lcov, parts


def test_a_failing_run_leaves_no_lcov_from_an_earlier_run(tmp_path: Path) -> None:
    lcov = tmp_path / "out" / "lcov.info"
    lcov.parent.mkdir(parents=True)
    lcov.write_text("SF:stale.rs\nend_of_record\n")
    (lcov.parent / "lcov.info.commit").write_text("0" * 40 + "\n")
    proc, lcov, _ = _run_shim(tmp_path, "exit 1\n", "{}")
    _check(proc.returncode != 0, proc.stdout + proc.stderr)
    _check(not lcov.exists(), "a failed run left the earlier run's lcov to be read as current")
    _check(not (lcov.parent / "lcov.info.commit").exists(), "the stale stamp outlived its lcov")


def test_a_passing_run_writes_the_lcov_stamped_with_the_commit_it_measured(tmp_path: Path) -> None:
    body = (
        'printf "%s" "$(cat "$STUB_SUMMARY")" >"$MONITOR_COV_SUMMARY"\n'
        'printf "SF:a.rs\\nend_of_record\\n" >"$MONITOR_COV_PARTS/part-1.info"\n'
    )
    summary = '{"crates": {"agent": [990, 1000], "multitop": [9900, 10000]}}'
    proc, lcov, _ = _run_shim(tmp_path, body, summary)
    _check(proc.returncode == 0, proc.stdout + proc.stderr)
    _check("SF:a.rs" in lcov.read_text(), "the run's parts were not written to the lcov")
    head = subprocess.run(
        ["git", "rev-parse", "HEAD"],  # noqa: S607 -- git from PATH
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=True,
        stdin=subprocess.DEVNULL,
    ).stdout.strip()
    stamp = (lcov.parent / "lcov.info.commit").read_text().strip()
    _check(stamp == head, f"stamp {stamp!r} is not the measured commit {head!r}")
