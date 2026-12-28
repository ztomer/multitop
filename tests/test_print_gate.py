"""Every library that runs under multitop's full-screen view denies the printing macros (MON.PRINTGATE).

An `eprintln!` there writes over the frame, and panics once the terminal is gone. clippy refuses it
in every crate whose lib.rs says so; this holds that each one does, a crate added later too.
"""

import tomllib
from pathlib import Path

CRATES = Path(__file__).resolve().parents[1] / "crates"
DENY = "#![deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)]"


def _linked(crate: Path, seen: set[Path]) -> set[Path]:
    """`crate` and every workspace crate it links, by the path dependencies of its manifest."""
    if crate not in seen:
        seen.add(crate)
        manifest = tomllib.loads((crate / "Cargo.toml").read_text())
        for dep in manifest.get("dependencies", {}).values():
            if isinstance(dep, dict) and "path" in dep:
                _linked((crate / dep["path"]).resolve(), seen)
    return seen


def test_every_library_under_the_view_denies_the_printing_macros():
    linked = _linked(CRATES / "multitop", set())
    names = {crate.name for crate in linked}
    if not {"multitop", "agent", "vault", "spawn"} <= names:
        why = f"the manifests were not read: only {sorted(names)}"
        raise AssertionError(why)
    silent = [c.name for c in linked if DENY not in (c / "src" / "lib.rs").read_text().splitlines()]
    if silent:
        why = f"src/lib.rs does not hold `{DENY}`: {sorted(silent)}"
        raise AssertionError(why)
