"""Vault tests do not pay for an unoptimised Argon2 in the dev and test builds.

Every vault-touching test derives an Argon2id key at the test parameters (t=1, 32 MiB, p=1). In
the dev profile argon2 and its blake2 compression function were compiled at opt-level 0, so one
derivation took 0.5-1 s: 410 vault/password/biometric tests spent 125.8 s of nextest wall, 58.0 s
over the per-process floor (MON.TAUDARGONDEV, 2026-12-06). Measured with the override on one tree:
`cargo nextest run -p multitop-vault` CPU 40.2 s -> 20.3 s, exec_time sum 76.0 s -> 50.3 s.

The override lives on `dev`, not `test`: the `test` profile inherits `dev` with its package
overrides, and goh's coverage step builds with `cargo test --no-run` under `cargo llvm-cov
show-env`, which is the test profile, so the gate's instrumented build gets the same optimised KDF.
The KDF parameters the tests assert are untouched; only how fast the same code runs changes.
"""

from __future__ import annotations

import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
KDF_CRATES = ("argon2", "blake2")  # the derivation and its compression function: the hot loop
OPTIMISED = 3


def _manifest() -> dict:
    return tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))


def _locked_names() -> set[str]:
    lock = tomllib.loads((ROOT / "Cargo.lock").read_text(encoding="utf-8"))
    return {pkg["name"] for pkg in lock.get("package", [])}


def test_the_dev_profile_optimises_the_kdf() -> None:
    overrides = _manifest().get("profile", {}).get("dev", {}).get("package", {})
    for crate in KDF_CRATES:
        assert overrides.get(crate, {}).get("opt-level") == OPTIMISED, (crate, overrides)  # noqa: S101


def test_the_kdf_override_names_crates_the_build_has() -> None:
    # An override naming a crate the graph no longer has is inert config that reads like a fix
    # (cargo only warns): a rename upstream would quietly bring the 0.5-1 s derivations back.
    locked = _locked_names()
    for crate in KDF_CRATES:
        assert crate in locked, crate  # noqa: S101


def test_the_test_profile_does_not_undo_it() -> None:
    profiles = _manifest().get("profile", {})
    test = profiles.get("test", {})
    assert test.get("inherits", "dev") == "dev", test  # noqa: S101
    for crate in KDF_CRATES:
        level = test.get("package", {}).get(crate, {}).get("opt-level", OPTIMISED)
        assert level == OPTIMISED, (crate, test)  # noqa: S101


def test_no_repo_cargo_config_undoes_it() -> None:
    # Cargo merges .cargo/config.toml profiles over the manifest's (Neon read, 2026-12-06): a
    # repo-local `[profile.dev.package.argon2] opt-level = 0` there would make the override inert.
    for name in ("config.toml", "config"):
        path = ROOT / ".cargo" / name
        if not path.is_file():
            continue
        dev = tomllib.loads(path.read_text(encoding="utf-8")).get("profile", {}).get("dev", {})
        for crate in KDF_CRATES:
            level = dev.get("package", {}).get(crate, {}).get("opt-level", OPTIMISED)
            assert level == OPTIMISED, (path, crate, dev)  # noqa: S101
