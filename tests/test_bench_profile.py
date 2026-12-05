"""The bench build tools/bench_check.py makes pays for no fat LTO.

`cargo bench` uses the `bench` profile, which inherits `release`: lto = "fat" and
codegen-units = 1, one thread linking the whole graph. The bench target also enables the
`test-suite` feature through multitop's self dev-dependency, so it never shared a unit with the
release build anyway: every push paid a second single-threaded fat-LTO build of multitop, 75-333 s
of the push gate (CIP.MONITOR.REGRESS, goh budget 2026-12-03).

The gate counts instructions retired per operation, so the profile is part of what it measures.
Measured 2026-12-05 on one tree: fat LTO / 1 unit read decode 31,032 and render 618,070; thin LTO
/ 16 units read 31,974 and 618,897 (+3.0%, +0.1%), well inside the ~1.3x and ~1.5x the budgets
leave, at 35 s against 190 s for a rebuild after a source change. lto = false read 32,849 /
637,311 and rebuilt every dependency besides, so thin it is.
"""

from __future__ import annotations

import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OPTIMISED = 3  # release's opt-level: the bench still counts the optimised code


def _effective(profiles: dict, name: str) -> dict:
    """A profile's settings with its `inherits` chain resolved (bench inherits release)."""
    own = dict(profiles.get(name, {}))
    parent = own.pop("inherits", "release" if name == "bench" else None)
    if parent is None or parent == name:
        return own
    return {**_effective(profiles, parent), **own}


def test_the_bench_profile_is_not_fat_lto() -> None:
    profiles = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["profile"]
    bench = _effective(profiles, "bench")
    assert bench.get("lto") not in ("fat", True), bench  # noqa: S101
    assert bench.get("codegen-units", 16) > 1, bench  # noqa: S101
    assert bench.get("opt-level") == OPTIMISED, bench  # noqa: S101


def test_the_release_profile_is_untouched() -> None:
    release = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["profile"]["release"]
    assert release["lto"] == "fat", release  # noqa: S101 -- what ships keeps its LTO
    assert release["codegen-units"] == 1, release  # noqa: S101
