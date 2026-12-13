"""No gate step in .gatesrc sizes a worker pool to the machine (MON.GATESRCNAUTO).

The pytest step ran xdist with `-n auto`: a worker per core, beside the two other
steps GOH_CI_JOBS runs at once, on a machine every lane's gate shares. goh's
check_worker_share (GOH.POOLSHARE2) refuses that shape and passed monitor only on
its seed; the live checkout refused it outright. The step now asks goh for the
gate's share. This reads the shape from goh's one definition
(lib/worker_share.py MACHINE_SIZED), so it judges exactly what the gate judges.
"""

from __future__ import annotations

import importlib.util
import os
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def machine_sized():
    goh = os.environ.get("GOH_DIR", "")
    path = Path(goh) / "lib" / "worker_share.py"
    spec = importlib.util.spec_from_file_location("_goh_worker_share", path)
    if not goh or spec is None or spec.loader is None or not path.is_file():
        # GOH_DIR must name a goh checkout holding lib/worker_share.py.
        raise FileNotFoundError(path)
    module = importlib.util.module_from_spec(spec)
    # Its siblings (gate_slot, ...) import by bare name, as goh's own callers run it.
    sys.path.insert(0, str(path.parent))
    try:
        spec.loader.exec_module(module)
    finally:
        sys.path.remove(str(path.parent))
    return module.MACHINE_SIZED


class GatesrcWorkerShare(unittest.TestCase):
    def test_no_gatesrc_line_sizes_a_pool_to_the_machine(self) -> None:
        shape = machine_sized()
        lines = (ROOT / ".gatesrc").read_text(encoding="utf-8").splitlines()
        sized = [
            f".gatesrc:{n}: {shape.search(line).group(0)}"
            for n, line in enumerate(lines, 1)
            if not line.lstrip().startswith("#") and shape.search(line)
        ]
        self.assertEqual(sized, [])

    def test_the_shape_is_seen_on_a_planted_line(self) -> None:
        self.assertIsNotNone(machine_sized().search("python3 -m pytest tests/ -q -n auto --dist loadscope"))
