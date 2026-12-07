"""tools/android_deprecations.py holds each deprecation by WHO calls it.

The ratchet once keyed a deprecation on its message alone, and held Gradle's
`Configuration.setVisible` as "AGP 9.4.1 calls it". Measured with --stacktrace
(MON.GRADLESETVISIBLE, 2026-12-06): 51 of the 55 calls came from AGP and 4 from
Kover 0.9.11, so the reason named one caller and silently held both, and AGP
calling it again after the bump to 9.5.3 would have passed unseen. These tests
pin the caller-keyed match on logs shaped exactly as Gradle 9.9.3 and the JVM
print them.
"""

import importlib.util
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[1]


def _module():
    spec = importlib.util.spec_from_file_location("android_deprecations", ROOT / "tools" / "android_deprecations.py")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


DEP = _module()


def _same(got: object, want: object) -> None:
    if got != want:
        msg = f"got  {got!r}\nwant {want!r}"
        raise AssertionError(msg)


SET_VISIBLE = (
    "The Configuration.setVisible(boolean) method has been deprecated. This is scheduled to be removed in"
    " Gradle 11. Consult the upgrading guide for further information: https://docs.gradle.org/9.9.3/userguide/"
    "upgrading_version_9.html#deprecate-visible-property"
)


def _gradle(message: str, *frames: str) -> str:
    """A Gradle deprecation as --stacktrace prints it: the message, then its stack, platform frames first."""
    conf = "org.gradle.api.internal.artifacts.configurations"
    stack = [
        f"{conf}.DefaultConfiguration.setVisible(DefaultConfiguration.java:374)",
        f"{conf}.DefaultLegacyConfiguration_Decorated.setVisible(Unknown Source)",
        *frames,
        "org.gradle.api.internal.DefaultMutationGuard$1.execute(DefaultMutationGuard.java:66)",
    ]
    return message + "\n" + "".join(f"\tat {f}\n" for f in stack)


AGP_CALLER = "com.android.build.gradle.internal.plugins.BasePlugin$Companion$createAndroidJdkImageConfiguration$1"
KOVER = _gradle(SET_VISIBLE, "kotlinx.kover.gradle.plugin.commons.ConfigurationsKt.asBucket(Configurations.kt:112)")
AGP = _gradle(SET_VISIBLE, f"{AGP_CALLER}.execute(BasePlugin.kt:362)")
UNSAFE = (
    "WARNING: A terminally deprecated method in sun.misc.Unsafe has been called\n"
    "WARNING: sun.misc.Unsafe::objectFieldOffset has been called by"
    " org.jetbrains.kotlin.com.intellij.util.containers.Unsafe (file:/x/kotlin-compiler-embeddable-2.2.21.jar)\n"
    "WARNING: Please consider reporting this to the maintainers of class"
    " org.jetbrains.kotlin.com.intellij.util.containers.Unsafe\n"
    "WARNING: sun.misc.Unsafe::objectFieldOffset will be removed in a future release\n"
)
SV_KEY = "Configuration.setVisible(boolean) method has been deprecated"
HELD_KOVER = [(SV_KEY, "kotlinx.kover", "Kover 0.9.11")]
NEW = "new deprecation (fix it, or hold it with a reason): "
STALE = "stale entry, no longer printed -- delete it: "


def test_a_deprecation_held_by_its_caller_passes():
    _same(DEP.problems(KOVER + KOVER, HELD_KOVER), [])


def test_the_same_message_from_an_unheld_caller_is_new():
    _same(
        DEP.problems(KOVER + AGP, HELD_KOVER),
        [f"{NEW}{SET_VISIBLE} @ {AGP_CALLER}.execute"],
    )


def test_an_entry_whose_caller_stopped_calling_is_stale():
    held = [*HELD_KOVER, (HELD_KOVER[0][0], "com.android.build", "AGP 9.4.1")]
    _same(
        DEP.problems(KOVER, held),
        [f"{STALE}{SV_KEY} @ com.android.build"],
    )


def test_the_jvm_names_the_caller_of_a_terminally_deprecated_method():
    held = [("terminally deprecated method in sun.misc.Unsafe", "org.jetbrains.kotlin.com.intellij", "ktlint")]
    _same(DEP.problems(UNSAFE, held), [])
    other = UNSAFE.replace("org.jetbrains.kotlin.com.intellij.util.containers.Unsafe (", "com.newplugin.Bad (")
    _same(
        DEP.problems(other, held),
        [
            f"{NEW}WARNING: A terminally deprecated method in sun.misc.Unsafe has been called @ com.newplugin.Bad",
            f"{STALE}terminally deprecated method in sun.misc.Unsafe @ org.jetbrains.kotlin.com.intellij",
        ],
    )


def test_a_caller_prefix_matches_whole_names_only():
    near = KOVER.replace("kotlinx.kover.gradle", "kotlinx.koverage")
    _same(
        DEP.problems(near, HELD_KOVER),
        [
            f"{NEW}{SET_VISIBLE} @ kotlinx.koverage.plugin.commons.ConfigurationsKt.asBucket",
            f"{STALE}{SV_KEY} @ kotlinx.kover",
        ],
    )


def test_a_stack_of_platform_frames_only_names_its_first_frame():
    log = "The Foo.bar() method has been deprecated.\n\tat org.gradle.api.internal.DefaultFoo.bar(DefaultFoo.java:20)\n"
    _same(DEP.problems(log, [("Foo.bar() method has been deprecated", "org.gradle", "Gradle's own")]), [])


def test_a_deprecation_without_a_caller_cannot_be_held():
    log = "w: file:///x/Foo.kt:10:5 'fun bar(): Unit' is deprecated.\n"
    _same(
        DEP.problems(log, [("is deprecated", "org.gradle", "x")]),
        [
            f"{NEW}{log.strip()} @ (no caller printed)",
            f"{STALE}is deprecated @ org.gradle",
        ],
    )


def test_frames_with_a_module_prefix_or_space_indent_are_read():
    log = (
        SET_VISIBLE + "\n"
        "    at java.base@25/java.lang.Thread.run(Thread.java:1)\n"
        "    at plugin.mod/kotlinx.kover.gradle.plugin.X.y(X.kt:1)\n"
    )
    _same(DEP.problems(log, HELD_KOVER), [])


@pytest.mark.parametrize(
    ("line", "want"),
    [
        ("setVisible | AGP", "names no caller"),
        ("setVisible @  | AGP", "names no caller"),
        ("setVisible @ kotlinx.kover", "without a reason"),
    ],
)
def test_an_entry_must_name_its_caller_and_reason(line, want):
    with pytest.raises(ValueError, match=want):
        DEP.entries(line + "\n")


def test_an_at_sign_inside_the_substring_is_kept():
    _same(DEP.entries("use of @Deprecated Foo @ com.x | why\n"), [("use of @Deprecated Foo", "com.x", "why")])


def test_the_ratchet_file_parses():
    held = DEP.entries((ROOT / "android" / "gradle_deprecations.txt").read_text(encoding="utf-8"))
    if not held:
        msg = "android/gradle_deprecations.txt holds no entry"
        raise AssertionError(msg)


def test_the_self_test_passes():
    _same(DEP.self_test(), 0)


def test_interleaved_jvm_warnings_from_parallel_workers_keep_their_caller():
    # ktlint's three Gradle workers each print the JVM's four-line block; on a
    # loaded push gate the blocks interleave, so a header is followed by another
    # header or a task line before its "has been called by" line (2026-12-06).
    header, called_by, *rest = UNSAFE.splitlines(keepends=True)
    log = header + header + "> Task :app:generateDebugRFile\n" + called_by + "".join(rest) + called_by + "".join(rest)
    held = [("terminally deprecated method in sun.misc.Unsafe", "org.jetbrains.kotlin.com.intellij", "ktlint")]
    _same(DEP.problems(log, held), [])


def test_a_jvm_warning_whose_caller_line_never_comes_cannot_be_held():
    header, called_by, *rest = UNSAFE.splitlines(keepends=True)
    log = header + header + called_by + "".join(rest)
    held = [("terminally deprecated method in sun.misc.Unsafe", "org.jetbrains.kotlin.com.intellij", "ktlint")]
    _same(
        DEP.problems(log, held),
        [f"{NEW}{header.strip()} @ (no caller printed)"],
    )
