"""An unsupported target is a hard BUILD failure of multitop, and every supported one builds.

House rule 3 (macOS Apple silicon, Linux x86_64/aarch64, 64-bit only), amended for multitop by
owner ruling 1027 (2026-12-13, MON.WINDOWS): Windows x86_64 is a best-effort target. Windows on
ARM and every 32-bit target stay a compile error, never a binary nobody has built or run.

The policy lives in one file, crates/multitop/src/platform.rs, whose const assertions are the
gate. This test compiles THAT file alone for each target (`rustc --emit=metadata`, a fraction of
a second: no dependency graph, no linker), so both directions are proven on the real compiler
rather than on a function that might not be the one the build evaluates.
"""

from __future__ import annotations

import functools
import os
import re
import subprocess
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[1]
PLATFORM = ROOT / "crates" / "multitop" / "src" / "platform.rs"
LIB = ROOT / "crates" / "multitop" / "src" / "lib.rs"

# (target, the reason the build must print). Each is a combination the policy names.
REJECTED = (
    ("x86_64-apple-darwin", "Intel Macs are not supported"),
    ("aarch64-pc-windows-msvc", "Windows on ARM is not supported"),
    ("i686-pc-windows-msvc", "64-bit only"),
    ("i686-unknown-linux-gnu", "64-bit only"),
)
ACCEPTED = (
    "aarch64-apple-darwin",
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-musl",
    "x86_64-pc-windows-msvc",
)


@functools.cache
def _sysroot() -> Path:
    return Path(
        subprocess.run(
            ["rustc", "--print", "sysroot"],  # noqa: S607
            capture_output=True,
            text=True,
            check=True,
            cwd=ROOT,
            stdin=subprocess.DEVNULL,
        ).stdout.strip()
    )


def _rustc(target: str, out_dir: Path) -> subprocess.CompletedProcess[str]:
    if not (_sysroot() / "lib" / "rustlib" / target).is_dir():
        pytest.fail(f"target {target} is not installed: rustup target add {target}")
    return subprocess.run(  # noqa: S603
        [  # noqa: S607
            "rustc",
            "--edition",
            "2021",
            "--crate-type",
            "lib",
            "--crate-name",
            "platform_gate",
            "--emit=metadata",
            "--target",
            target,
            "--out-dir",
            str(out_dir),
            str(PLATFORM),
        ],
        capture_output=True,
        text=True,
        check=False,
        cwd=ROOT,
        stdin=subprocess.DEVNULL,
        env={**os.environ, "RUSTFLAGS": ""},
    )


@pytest.mark.parametrize(("target", "reason"), REJECTED)
def test_an_unsupported_target_fails_to_build(target: str, reason: str, tmp_path: Path) -> None:
    run = _rustc(target, tmp_path)
    assert run.returncode != 0, f"{target} built; the gate let it through"  # noqa: S101
    assert reason in run.stderr, run.stderr  # noqa: S101


@pytest.mark.parametrize("target", ACCEPTED)
def test_a_supported_target_builds(target: str, tmp_path: Path) -> None:
    run = _rustc(target, tmp_path)
    assert run.returncode == 0, run.stderr  # noqa: S101


def test_the_gate_is_part_of_the_crate() -> None:
    # A policy file the crate does not declare is never compiled with it: the gate would be inert.
    assert re.search(r"^(pub )?mod platform;$", LIB.read_text(encoding="utf-8"), re.MULTILINE)  # noqa: S101
