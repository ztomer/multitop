"""An unsupported target is a hard BUILD failure of multitop, and every supported one builds.

House rule 3 (macOS Apple silicon, Linux x86_64/aarch64, 64-bit only), amended for multitop by
owner rulings 1027, 1041 and 1044 (2026-12-13, MON.WINDOWS): Windows x86_64 and aarch64 are
best-effort targets. 32-bit Windows, any other Windows arch (arm64ec) and every 32-bit target
stay a compile error, never a binary nobody has built or run.

The policy lives in one file, crates/multitop/src/platform.rs, whose const assertions are the
gate. This test compiles THAT file alone for each target (`rustc --emit=metadata`, a fraction of
a second: no dependency graph, no linker), so both directions are proven on the real compiler
rather than on a function that might not be the one the build evaluates.
"""

from __future__ import annotations

import functools
import json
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
    ("arm64ec-pc-windows-msvc", "Windows x86_64 and aarch64 only"),
    ("i686-pc-windows-msvc", "64-bit only"),
    ("i686-unknown-linux-gnu", "64-bit only"),
    # Not x86: a width check regressed to `arch == "x86"` would pass both i686 cases.
    ("armv7-unknown-linux-gnueabihf", "64-bit only"),
)
ACCEPTED = (
    "aarch64-apple-darwin",
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-musl",
    "x86_64-pc-windows-msvc",
    "aarch64-pc-windows-msvc",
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
            "--error-format=json",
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
    # The const assertion itself (E0080) must carry the reason, not some other error whose
    # rendered snippet happens to echo the text.
    fired = [
        d["message"]
        for d in map(json.loads, filter(None, run.stderr.splitlines()))
        if (d.get("code") or {}).get("code") == "E0080"
    ]
    assert any(reason in m for m in fired), run.stderr  # noqa: S101


@pytest.mark.parametrize("target", ACCEPTED)
def test_a_supported_target_builds(target: str, tmp_path: Path) -> None:
    run = _rustc(target, tmp_path)
    assert run.returncode == 0, run.stderr  # noqa: S101


def test_the_gate_is_part_of_the_crate() -> None:
    # A policy file the crate does not compile is inert. Each way to compile it out is refused:
    # an attribute on the declaration (above it, past comments and blank lines), a crate-level
    # `#![cfg]`, a cfg inside the policy file, and a `[lib]` table that moves the crate root.
    lines = LIB.read_text(encoding="utf-8").splitlines()
    at = [i for i, line in enumerate(lines) if re.fullmatch(r"(pub )?mod platform;", line)]
    assert len(at) == 1, at  # noqa: S101
    above = next(
        (line.strip() for line in reversed(lines[: at[0]]) if line.strip() and not line.strip().startswith("//")),
        "",
    )
    assert not above.startswith("#[") and not above.endswith(")]"), above  # noqa: S101
    assert not any(line.lstrip().startswith("#![cfg") for line in lines)  # noqa: S101
    assert "cfg" not in PLATFORM.read_text(encoding="utf-8")  # noqa: S101
    manifest = (ROOT / "crates" / "multitop" / "Cargo.toml").read_text(encoding="utf-8")
    assert not re.search(r"^\[lib\]|^autolib", manifest, re.MULTILINE)  # noqa: S101
