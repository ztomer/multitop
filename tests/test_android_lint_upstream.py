"""A newer release published upstream is the upgrade window's finding, not a push red (MON.ANDROIDLINTNEWER).

Android lint's version detectors read Google Maven, Maven Central and services.gradle.org, so a release
someone else published turned the push gate red with no change here (it blocked v0.70.0: "A newer version
of Gradle than 9.9.3 is available: 9.9.4"). Those ids, and only those, are `informational` at push: the
gate prints each as a warning and the upgrade lane's step (GOH_UPGRADE_STEPS) fails on it. Every other
finding, at any severity, still fails the push.
"""

from __future__ import annotations

import importlib.util
import re
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[1]
IDS = ROOT / "android" / "lint_upstream_ids.txt"
GRADLE = ROOT / "android" / "app" / "build.gradle.kts"


def _tool():
    spec = importlib.util.spec_from_file_location("android_lint_upstream", ROOT / "tools" / "android_lint_upstream.py")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def _issue(iid: str, message: str, severity: str = "Informational") -> str:
    return (
        f'    <issue id="{iid}" severity="{severity}" message="{message}" category="Correctness"'
        f' priority="4" summary="s">\n        <location file="build.gradle.kts" line="1" column="1"/>\n'
        f"    </issue>\n"
    )


def _report(tmp: Path, *issues: str) -> Path:
    p = tmp / "lint-results-debug.xml"
    p.write_text(
        '<?xml version="1.0" encoding="UTF-8"?>\n<issues format="6" by="lint 9.5.3">\n'
        + "".join(issues)
        + "</issues>\n"
    )
    return p


# The two findings that blocked v0.70.0, as lint wrote them (planted: versions a release behind).
OUTDATED = (
    _issue("AndroidGradlePluginVersion", "A newer version of Gradle than 9.9.3 is available: 9.9.4"),
    _issue("GradleDependency", "A newer version of androidx.camera:camera-view than 1.6.0 is available: 1.7.0"),
)


def test_an_outdated_version_leaves_the_push_green_and_says_so(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    assert _tool().main(["--report", str(_report(tmp_path, *OUTDATED))]) == 0  # noqa: S101
    said = capsys.readouterr()
    out = said.out + said.err
    assert "9.9.4" in out, out  # noqa: S101
    assert "androidx.camera:camera-view than 1.6.0" in out, out  # noqa: S101


def test_the_upgrade_window_fails_on_the_same_outdated_version(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    assert _tool().main(["--report", str(_report(tmp_path, *OUTDATED)), "--strict"]) == 1  # noqa: S101
    said = capsys.readouterr()
    assert "androidx.camera:camera-view than 1.6.0" in said.out + said.err  # noqa: S101


def test_the_upgrade_window_passes_when_nothing_is_behind(tmp_path: Path) -> None:
    assert _tool().main(["--report", str(_report(tmp_path)), "--strict"]) == 0  # noqa: S101


@pytest.mark.parametrize("severity", ["Fatal", "Error", "Warning", "Informational"])
def test_a_finding_off_the_list_fails_the_push_at_any_severity(tmp_path: Path, severity: str) -> None:
    planted = _report(
        tmp_path, *OUTDATED, _issue("UnusedResources", "The resource R.string.x appears to be unused", severity)
    )
    assert _tool().main(["--report", str(planted)]) == 1  # noqa: S101


def test_a_listed_id_saying_anything_but_a_newer_release_fails_the_push(tmp_path: Path) -> None:
    planted = _report(tmp_path, _issue("GradleDependency", "A version of com.x:y is known to be insecure"))
    assert _tool().main(["--report", str(planted)]) == 1  # noqa: S101


def test_a_missing_or_unreadable_report_fails_rather_than_reading_as_clean(tmp_path: Path) -> None:
    assert _tool().main(["--report", str(tmp_path / "none.xml")]) == 1  # noqa: S101
    bad = tmp_path / "bad.xml"
    bad.write_text("<issues")
    assert _tool().main(["--report", str(bad)]) == 1  # noqa: S101
    other = tmp_path / "other.xml"
    other.write_text("<checkstyle/>")
    assert _tool().main(["--report", str(other)]) == 1  # noqa: S101


def test_the_list_is_closed_to_the_three_upstream_release_detectors() -> None:
    """Adding an id here is a test edit, never a quiet line in a data file: the list is the one place
    a lint finding stops failing the push, so it holds only the detectors whose verdict moves when a
    third party publishes. OldTargetApi is not one: it compares targetSdk with the API levels compiled
    into lint, so it moves only when this repo moves AGP."""
    assert _tool().upstream_ids(IDS) == {"GradleDependency", "NewerVersionAvailable", "AndroidGradlePluginVersion"}  # noqa: S101


def test_the_build_applies_the_list_and_nothing_else_lowers_a_lint() -> None:
    text = GRADLE.read_text()
    lint = re.search(r"\n    lint \{\n(.*?)\n    \}\n", text, re.DOTALL)
    assert lint, "android/app/build.gradle.kts has no lint block"  # noqa: S101
    body = "\n".join(line.split("//")[0] for line in lint.group(1).splitlines())
    for on in ("warningsAsErrors = true", "abortOnError = true", "checkAllWarnings = true", "checkTestSources = true"):
        assert on in body, on  # noqa: S101
    for lowered in (
        "disable",
        "ignoreWarnings",
        "ignoreTestSources",
        "baseline",
        "lintConfig",
        "warning +=",
        "warning.add",
    ):
        assert lowered not in body, f"the lint block lowers a check: {lowered}"  # noqa: S101
    assert body.count("informational") == 1, "one severity override, the upstream list's"  # noqa: S101
    assert "lint_upstream_ids.txt" in body  # noqa: S101
    assert not list((ROOT / "android").rglob("lint.xml")), "a lint.xml would override severities beside the block"  # noqa: S101


def test_the_push_reads_the_report_and_the_upgrade_lane_runs_the_strict_step() -> None:
    gate = (ROOT / "tools" / "android_gate.sh").read_text()
    assert "tools/android_lint_upstream.py --report" in gate  # noqa: S101
    gatesrc = (ROOT / ".gatesrc").read_text()
    upgrade = re.search(r"^GOH_UPGRADE_STEPS='([^']*)'", gatesrc, re.MULTILINE)
    ci = re.search(r"^GOH_CI_STEPS='([^']*)'", gatesrc, re.MULTILINE)
    assert upgrade and "tools/android_lint_upstream.sh" in upgrade.group(1)  # noqa: S101
    assert ci and "android_lint_upstream.sh" not in ci.group(1)  # noqa: S101
    step = (ROOT / "tools" / "android_lint_upstream.sh").read_text()
    assert "--strict" in step  # noqa: S101
