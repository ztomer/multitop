"""Windows builds say, wherever a user meets them, that they are best effort and untested.

Owner ruling 1027 (2026-12-13, MON.WINDOWS; x86_64 and aarch64 by rulings 1041/1044): Windows ships
"as best effort only and with a disclaimer that windows builds are untested". The two places a user
meets a Windows build are README's platform text and the GitHub release the .exe is attached to; the
release notes come from tools/release_notes.py, which release.sh runs, so the disclaimer is in every
release by construction rather than by whoever writes the CHANGELOG stanza remembering it.
"""

from __future__ import annotations

import importlib.util
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DISCLAIMER = re.compile(r"Windows builds are best effort and untested", re.IGNORECASE)


def _notes_module():
    spec = importlib.util.spec_from_file_location("release_notes", ROOT / "tools" / "release_notes.py")
    assert spec and spec.loader  # noqa: S101
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def test_readme_carries_the_disclaimer() -> None:
    assert DISCLAIMER.search((ROOT / "README.md").read_text(encoding="utf-8"))  # noqa: S101


def test_release_notes_carry_the_stanza_and_the_disclaimer() -> None:
    changelog = "# Changelog\n\n## v1.2.3 - 2026-12-13\n\n- a fix\n\n## v1.2.2\n\n- older\n"
    notes = _notes_module().notes("1.2.3", changelog)
    assert notes.startswith("## v1.2.3"), notes  # noqa: S101
    assert "older" not in notes, notes  # noqa: S101
    assert DISCLAIMER.search(notes), notes  # noqa: S101


def test_a_release_with_no_stanza_still_carries_the_disclaimer() -> None:
    notes = _notes_module().notes("9.9.9", "# Changelog\n")
    assert notes.startswith("multitop 9.9.9"), notes  # noqa: S101
    assert DISCLAIMER.search(notes), notes  # noqa: S101


def test_release_sh_takes_its_notes_from_the_tool() -> None:
    # The notes the release publishes are the tool's, not a second copy of its logic.
    script = (ROOT / "release.sh").read_text(encoding="utf-8")
    assert re.search(r'python3 tools/release_notes\.py "\$\{VER\}" CHANGELOG\.md > "\$\{NOTES\}"', script)  # noqa: S101


# Rulings 1041/1044: Windows x86_64 AND aarch64. Every name the workflow attaches is the one the
# README and the notes tell the user to download, so a renamed or dropped arch goes red here.
EXES = ("multitop-windows-x86_64.exe", "multitop-windows-aarch64.exe")


def test_the_readme_and_the_notes_name_both_windows_builds() -> None:
    readme = (ROOT / "README.md").read_text(encoding="utf-8")
    notes = _notes_module().notes("9.9.9", "# Changelog\n")
    workflow = (ROOT / ".github" / "workflows" / "windows.yml").read_text(encoding="utf-8")
    for exe in EXES:
        assert exe in readme, exe  # noqa: S101
        assert exe in notes, exe  # noqa: S101
        assert exe.removeprefix("multitop-windows-").removesuffix(".exe") in workflow, exe  # noqa: S101
    assert "windows-11-arm" in workflow  # noqa: S101
