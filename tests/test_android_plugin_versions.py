"""The upgrade window's plugin check (MON.GRADLEPLUGINVERS): a stale Gradle plugin is a red step.

Every case is planted offline: a build file, the plugin lock Gradle writes, and the registries'
maven-metadata.xml served through the injected fetch, so nothing here reads the network.
"""

from __future__ import annotations

import importlib.util
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[1]
KTLINT = "org.jlleitschuh.gradle.ktlint"
KOTLIN = "org.jetbrains.kotlin.android"
PORTAL = "https://plugins.gradle.org/m2"
CENTRAL = "https://repo1.maven.org/maven2"


def _tool():
    spec = importlib.util.spec_from_file_location(
        "android_plugin_versions", ROOT / "tools" / "android_plugin_versions.py"
    )
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


TOOL = _tool()


def _meta(plugin: str, *versions: str) -> str:
    vs = "".join(f"<version>{v}</version>" for v in versions)
    return (
        f"<metadata><groupId>{plugin}</groupId><artifactId>{plugin}.gradle.plugin</artifactId>"
        f"<versioning><release>{versions[-1]}</release><versions>{vs}</versions></versioning></metadata>"
    )


def _url(repo: str, plugin: str) -> str:
    return f"{repo}/{plugin.replace('.', '/')}/{plugin}.gradle.plugin/maven-metadata.xml"


def _fetch(served: dict[str, tuple[int, str]], asked: list[str] | None = None):
    def fetch(url: str) -> tuple[int, str]:
        if asked is not None:
            asked.append(url)
        return served.get(url, (404, ""))

    return fetch


def _build(tmp: Path, declared: dict[str, str], locked: dict[str, str] | None = None) -> Path:
    android = tmp / "android"
    android.mkdir()
    lines = "".join(f'    id("{p}") version "{v}" apply false\n' for p, v in declared.items())
    (android / "build.gradle.kts").write_text(f"plugins {{\n{lines}}}\n")
    lock = "".join(f"{p}:{p}.gradle.plugin:{v}=classpath\n" for p, v in (locked or declared).items())
    (android / "buildscript-gradle.lockfile").write_text("# Gradle lock\n" + lock + "empty=\n")
    return android


def _run(android: Path, fetch, capsys: pytest.CaptureFixture[str]) -> tuple[int, str]:
    code = TOOL.main(["--android", str(android)], fetch=fetch)
    return code, capsys.readouterr().err


CURRENT = {_url(PORTAL, KTLINT): (200, _meta(KTLINT, "14.1.0", "14.2.0", "15.0.0-rc1"))}


def test_a_planted_outdated_plugin_fails_naming_the_newer_release(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    code, err = _run(_build(tmp_path, {KTLINT: "14.1.0"}), _fetch(CURRENT), capsys)
    assert code == 1, err  # noqa: S101
    assert f"{KTLINT} 14.1.0: the newest stable release is 14.2.0" in err  # noqa: S101


def test_the_newest_stable_passes_and_a_pre_release_is_never_the_newest(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    code, err = _run(_build(tmp_path, {KTLINT: "14.2.0"}), _fetch(CURRENT), capsys)
    assert (code, err) == (0, "")  # noqa: S101


def test_a_declared_version_the_lock_overrides_is_red(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    # The lock acts as `strictly`: Gradle resolves 14.2.0 here without a word (probed 2026-12-13).
    android = _build(tmp_path, {KTLINT: "14.1.0"}, locked={KTLINT: "14.2.0"})
    code, err = _run(android, _fetch(CURRENT), capsys)
    assert code == 1  # noqa: S101
    assert f"{KTLINT} is declared 14.1.0 but buildscript-gradle.lockfile resolves 14.2.0" in err  # noqa: S101


def test_versions_from_every_repository_are_merged(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    asked: list[str] = []
    served = {
        _url(CENTRAL, KOTLIN): (200, _meta(KOTLIN, "2.4.21")),
        _url(PORTAL, KOTLIN): (200, _meta(KOTLIN, "2.4.21", "2.5.0-Beta1", "2.5.0")),
    }
    code, err = _run(_build(tmp_path, {KOTLIN: "2.4.21"}), _fetch(served, asked), capsys)
    assert code == 1 and "the newest stable release is 2.5.0" in err  # noqa: S101
    assert asked == [_url(r, KOTLIN) for r in TOOL.REPOS]  # noqa: S101


@pytest.mark.parametrize(
    ("served", "said"),
    [
        ({}, "no repository publishes"),
        ({_url(CENTRAL, KTLINT): (503, "")}, "answered HTTP 503"),
        ({_url(PORTAL, KTLINT): (200, "<html>captive portal</html>")}, "is metadata for None"),
        ({_url(PORTAL, KTLINT): (200, "not xml")}, "is no maven metadata"),
    ],
)
def test_a_registry_that_cannot_answer_refuses(
    tmp_path: Path, capsys: pytest.CaptureFixture[str], served: dict[str, tuple[int, str]], said: str
) -> None:
    code, err = _run(_build(tmp_path, {KTLINT: "14.2.0"}), _fetch(served), capsys)
    assert code == 1 and said in err and "nothing is judged" in err, err  # noqa: S101


def test_a_missing_or_empty_lock_refuses(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    android = _build(tmp_path, {KTLINT: "14.2.0"})
    (android / "buildscript-gradle.lockfile").write_text("empty=\n")
    assert _run(android, _fetch(CURRENT), capsys)[0] == 1  # noqa: S101
    (android / "buildscript-gradle.lockfile").unlink()
    code, err = _run(android, _fetch(CURRENT), capsys)
    assert code == 1 and "no plugin lock" in err  # noqa: S101


def test_a_locked_version_no_repository_lists_is_red(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    code, err = _run(_build(tmp_path, {KTLINT: "14.3.0"}), _fetch(CURRENT), capsys)
    assert code == 1 and "no repository lists that version" in err  # noqa: S101


def test_a_declared_but_unlocked_plugin_is_red(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    android = _build(tmp_path, {KTLINT: "14.2.0", KOTLIN: "2.5.0"}, locked={KTLINT: "14.2.0"})
    code, err = _run(android, _fetch(CURRENT), capsys)
    assert code == 1 and f"{KOTLIN} 2.5.0 is declared but" in err  # noqa: S101


@pytest.mark.parametrize(
    ("declared", "newest", "behind"),
    [
        ("1.9", "1.9.0", False),
        ("1.9.0", "1.9", False),
        ("9.6.0-rc01", "9.6.0", True),
        ("9.6.0-rc01", "9.5.3", False),
        ("2.4.21", "2.4.22", True),
        ("14.10.0", "14.9.0", False),
    ],
)
def test_staleness_compares_numbers(declared: str, newest: str, behind: bool) -> None:
    assert TOOL.stale(declared, newest) is behind  # noqa: S101


def test_the_real_build_locks_every_plugin_it_declares() -> None:
    android = ROOT / "android"
    lock = (android / "buildscript-gradle.lockfile").read_text()
    locked = dict(TOOL.MARKER.findall(lock))
    declared = dict(TOOL.DECLARED.findall((android / "build.gradle.kts").read_text()))
    assert declared and declared == {p: locked.get(p) for p in declared}  # noqa: S101


def test_the_upgrade_step_runs_the_plugin_check_and_fails_on_it() -> None:
    step = (ROOT / "tools" / "android_lint_upstream.sh").read_text()
    assert "python3 tools/android_plugin_versions.py || stale_plugin=1" in step  # noqa: S101
    assert '[ "$stale_plugin" = 0 ] ||\n    die ' in step  # noqa: S101
    assert "plugins.gradle.org/m2/" in step  # noqa: S101 -- the portal is probed before anything is judged
