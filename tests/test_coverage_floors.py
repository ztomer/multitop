"""Every lowered crate floor in tools/coverage_floors.json records its runs of one tree (MON.COVMEASURED).

monitor's Rust line count moves on a fixed tree (agent 90.35..90.50, multitop 89.67..89.82, vault
90.52..90.76 on 2026-11-18). A floor set from one run reds an unchanged tree whenever a later run
lands lower, so each lowered entry carries `"measured": [...]`, two or more runs, and goh's floor
loader (gates/_lcov_floor_maps.py, GOH.COVNONDET) refuses a floor above the lowest of them. This
test asks that loader, the one the coverage gate uses, rather than restating its rule.
"""

from __future__ import annotations

import json
import os
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
FLOORS = ROOT / "tools" / "coverage_floors.json"
# goh refuses a `measured` list shorter than this: one run is no spread.
MIN_RUNS = 2


def _goh() -> Path:
    for candidate in (
        os.environ.get("GOH_DIR"),
        ROOT / ".gates_of_heck",
        Path.home() / ".local" / "share" / "goh" / "root",
    ):
        if candidate and (Path(candidate) / "gates" / "_lcov_floor_maps.py").is_file():
            return Path(candidate)
    msg = "no gates_of_heck checkout (GOH_DIR) -- the floor loader lives in its gates/"
    raise AssertionError(msg)


def _crate_floors() -> dict:
    return json.loads(FLOORS.read_text(encoding="utf-8"))["crate_floors"]


def test_every_lowered_crate_floor_records_two_or_more_runs() -> None:
    thin = {
        name: entry.get("measured")
        for name, entry in _crate_floors().items()
        if not (isinstance(entry.get("measured"), list) and len(entry["measured"]) >= MIN_RUNS)
    }
    if thin:
        msg = f"crate floors without two or more measured runs of one tree: {thin}"
        raise AssertionError(msg)


def test_goh_floor_loader_accepts_every_crate_floor() -> None:
    sys.path.insert(0, str(_goh() / "gates"))
    try:
        from _lcov_floor_maps import load_entries  # noqa: PLC0415 -- goh's gates/ joins sys.path here
    finally:
        sys.path.pop(0)
    loaded = load_entries(_crate_floors(), "crate_floors", str(FLOORS))
    if loaded is None:
        msg = "goh's floor loader refused tools/coverage_floors.json (its reason is on stderr)"
        raise AssertionError(msg)
    high = [name for name, entry in _crate_floors().items() if loaded[name][0] > min(entry["measured"])]
    if high:
        msg = f"floors above their lowest measured run: {high}"
        raise AssertionError(msg)
