"""A doc that calls an AGP release the newest names the one the build declares (MON.DECISIONSAGP).

The build has no version catalog: android/build.gradle.kts's plugins block is where the Android
Gradle Plugin version is declared, so that is the one source read here. The AGP 9.5.3 move
(824727d) left docs/DECISIONS.md saying "AGP 9.5.1, newest stable" until the decision holding it
was retired; nothing compared the two. Every "AGP x.y.z, (the) newest stable" claim in the
standing docs and in the build file's own comment is held to the declared version.
"""

from __future__ import annotations

import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BUILD = ROOT / "android" / "build.gradle.kts"
# The files that speak in the present tense; CHANGELOG.md is history and may name old releases.
CURRENT = (ROOT / "docs" / "DECISIONS.md", ROOT / "docs" / "roadmap.md", BUILD)

DECLARED = re.compile(r'id\("com\.android\.application"\)\s+version\s+"([^"]+)"')
NEWEST = re.compile(r"AGP\s+(\d+(?:\.\d+)+)\s*[,:]?\s*(?:the\s+)?newest\s+stable")

# The line docs/DECISIONS.md carried before 7749263 (MON.PUSHRETIRE), while the build was on 9.5.3.
STALE = "lint 32.4.1 (AGP 9.4.1), 32.5.1 (AGP 9.5.1, newest stable) and 32.6.0-alpha03,\n"


def declared_agp(build_text: str) -> str:
    found = DECLARED.findall(build_text)
    assert len(found) == 1, f"expected one com.android.application version in the build, found {found}"  # noqa: S101
    return found[0]


def wrong_claims(text: str, agp: str) -> list[str]:
    """Each release `text` calls the newest stable AGP that is not `agp`."""
    return [v for v in NEWEST.findall(text) if v != agp]


def test_the_build_declares_one_agp_and_its_own_comment_claims_it() -> None:
    text = BUILD.read_text()
    agp = declared_agp(text)
    # Non-vacuous: the pattern finds the build file's own claim, and it agrees.
    assert NEWEST.findall(text) == [agp]  # noqa: S101


def test_the_stale_decisions_line_is_caught() -> None:
    assert wrong_claims(STALE, "9.5.3") == ["9.5.1"]  # noqa: S101
    assert wrong_claims(STALE, "9.5.1") == []  # noqa: S101


def test_no_current_doc_calls_another_agp_the_newest() -> None:
    agp = declared_agp(BUILD.read_text())
    wrong = {str(p.relative_to(ROOT)): w for p in CURRENT if p.exists() and (w := wrong_claims(p.read_text(), agp))}
    assert not wrong, f"the build declares AGP {agp}; these name another as the newest stable: {wrong}"  # noqa: S101
