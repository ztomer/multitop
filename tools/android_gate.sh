#!/usr/bin/env bash
# The Android companion's gate (android/, docs/roadmap.md A2): ktlint, Android
# lint and the Kotlin compiler with warnings as errors, the JVM unit tests, and
# a debug APK, the end-to-end test against a real `multitop --serve` (built here),
# and the line-coverage floor (Kover, tools/android_coverage_floor.txt:
# one whole number, read by the Gradle build and recorded in docs/roadmap.md A2.2) --
# then two checks Gradle cannot make itself:
#
#   * every deprecation the build prints is held, by its caller and with its
#     reason, in android/gradle_deprecations.txt (tools/android_deprecations.py, a ratchet:
#     a new one fails, and an entry that stopped firing fails until deleted);
#   * the APK packages 64-bit ABIs only.
#
# Run by the pre-push hook (GOH_CI_STEPS) and by CI's android job, the same
# command in both; tools/check_gate_parity.py fails either one dropping it.
#
#   tools/android_gate.sh               the gate
#   tools/android_gate.sh --check-host  only the build-host policy (tests/test_android_gate.py)
#   tools/android_gate.sh --e2e-binary  only the end-to-end test's guarded multitop, its path printed
#
# Build hosts (house platform policy): macOS on Apple silicon, Linux on x86_64
# or aarch64. Anything else is refused, never built "best effort".
# MONITOR_ANDROID_BUILD_OS / MONITOR_ANDROID_BUILD_ARCH override uname, so both
# directions of that rule are testable on one machine.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
GOH="${GOH_DIR:-${GOH:-$HOME/.local/share/goh/root}}"
# shellcheck source=/dev/null # goh's tui/lib.sh: outside this repo; gates_of_heck lints it
. "$GOH/tui/lib.sh"

# The host, read in process (no `uname` started per value): bash's own $OSTYPE and $HOSTTYPE,
# spelled as uname spells them (Apple silicon's bash says aarch64 where uname says arm64).
case "$OSTYPE" in
    darwin*) os=Darwin ;;
    linux*) os=Linux ;;
    *) os="$OSTYPE" ;;
esac
arch="$HOSTTYPE"
[ "$os/$arch" = Darwin/aarch64 ] && arch=arm64
os="${MONITOR_ANDROID_BUILD_OS:-$os}"
arch="${MONITOR_ANDROID_BUILD_ARCH:-$arch}"
case "$os/$arch" in
    Darwin/arm64 | Linux/x86_64 | Linux/aarch64) ;;
    *) die "unsupported build host $os/$arch -- the Android gate runs on macOS/arm64, Linux/x86_64 or Linux/aarch64 only" ;;
esac
if [ "${1:-}" = --check-host ]; then
    ok "build host $os/$arch"
    exit 0
fi

# The end-to-end test drives the REAL `multitop --serve`: tools/android_e2e_binary.py builds the
# guarded test build (MON.ANDROIDGATEGUARD) and prints its path, refusing one without the feature.
if [ "${1:-}" = --e2e-binary ]; then
    # Only the end-to-end binary: build it and print its path (tests/test_android_gate.py).
    exec python3 tools/android_e2e_binary.py
fi

# Under --warning-mode=all (android/gradle.properties) Kotlin 2.5.0's Gradle plugin hands every compiler
# message to Gradle's Problems API and throws on the first error it replays: a -Werror build then says
# "warnings found and -Werror specified" and drops the warning itself. Only a failed build pays for
# this: the two Kotlin compilations run again in the mode that prints each message with its file and line.
name_kotlin_findings() {
    grep -q 'Kotlin compiler error' "$1" || return 0
    info "Kotlin's own messages, read again with --warning-mode=summary"
    (cd android && "${MONITOR_ANDROID_GRADLEW:-./gradlew}" --no-daemon --console=plain --warning-mode=summary \
        --continue compileDebugKotlin compileDebugUnitTestKotlin 2>&1 </dev/null) | sed -n -e '/^[ew]: /p' >&2 || true
}
if [ "${1:-}" = --name-kotlin-findings ]; then
    # Only the naming of a failed build's Kotlin findings, from its log $2 (tests/test_android_gate.py).
    name_kotlin_findings "$2"
    exit 0
fi

# The SDK. Never skipped: a missing SDK is a red gate that says how to fix it.
sdk="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"
if [ -z "$sdk" ] && [ "$os" = Darwin ] && [ -d "$HOME/Library/Android/sdk" ]; then
    sdk="$HOME/Library/Android/sdk"
fi
if [ -z "$sdk" ] || [ ! -d "$sdk" ]; then
    err "no Android SDK: ANDROID_HOME is unset or not a directory${sdk:+ ($sdk)}"
    info "install it: brew install --cask android-commandlinetools (macOS), or Google's cmdline-tools zip (Linux)"
    info "then: sdkmanager --licenses && sdkmanager 'platform-tools' 'platforms;android-37.2'"
    die "export ANDROID_HOME=<sdk dir> and re-run tools/android_gate.sh"
fi
[ -f "$sdk/licenses/android-sdk-license" ] ||
    die "the SDK licences at $sdk are not accepted -- run: sdkmanager --licenses"
command -v java >/dev/null 2>&1 || die "no JDK on PATH -- install one (macOS: brew install --cask temurin)"
export ANDROID_HOME="$sdk"

command -v cargo >/dev/null 2>&1 || die "no cargo on PATH -- the Android end-to-end test needs multitop built (rustup.rs)"
MULTITOP_BIN="$(python3 tools/android_e2e_binary.py)" || die "building the guarded multitop failed -- the Android end-to-end test drives it"
[ -x "$MULTITOP_BIN" ] || die "cargo built no multitop executable (got '$MULTITOP_BIN')"
export MULTITOP_BIN
ok "multitop built for the end-to-end test, with the test-suite guard"

log="$(mktemp "${TMPDIR:-/tmp}/multitop-android.XXXXXX")"
trap 'rm -f "$log"' EXIT

section "android companion"
# `clean` first: a task Gradle skips as up to date prints none of its warnings,
# so the deprecation ratchet below would see a different log on every run.
# --stacktrace: every deprecation prints the stack that names its caller, and
# the ratchet holds each one by caller, never by message alone.
floor="$(tr -d '[:space:]' <tools/android_coverage_floor.txt)"
case "$floor" in
    '' | *[!0-9]*) die "tools/android_coverage_floor.txt must hold one whole number, found '$floor'" ;;
esac
info "ktlint, lint, unit tests, a ${floor}% line-coverage floor and a debug build from clean (warnings are errors)"
if ! (cd android && ./gradlew --no-daemon --console=plain --stacktrace \
    clean ktlintCheck lintDebug testDebugUnitTest koverVerify assembleDebug) >"$log" 2>&1 </dev/null; then
    python3 "$GOH/lib/fail_lines.py" "$log" >&2 || true
    tail -60 "$log" >&2
    name_kotlin_findings "$log"
    die "the Android build, lint or unit tests failed"
fi
ok "ktlint, lint, unit tests, coverage floor ${floor}% and build"

# A newer upstream release (library, AGP, Gradle) is the upgrade window's finding, not a push red
# (MON.ANDROIDLINTNEWER): lint keeps those ids informational and this prints each one; any other
# finding in the report, at any severity, still fails here.
python3 tools/android_lint_upstream.py --report android/app/build/reports/lint-results-debug.xml ||
    die "the lint report holds a finding that is no upstream-release notice"

python3 tools/android_deprecations.py --self-test >/dev/null ||
    die "android_deprecations.py's self-test failed -- it cannot be trusted"
if ! python3 tools/android_deprecations.py "$log" android/gradle_deprecations.txt; then
    # The log is deleted on exit: show the lines the ratchet read, so a
    # mismatch seen only on the push gate can be diagnosed from its output.
    grep -n -i -A3 -e deprecated -e 'has been called by' "$log" | grep -v -e '^[0-9]*-.at org\.gradle' >&2 || true
    die "the build's deprecations do not match android/gradle_deprecations.txt"
fi
ok "deprecations held by the ratchet, none new"

apk=android/app/build/outputs/apk/debug/app-debug.apk
[ -f "$apk" ] || die "Gradle reported success but wrote no $apk"
python3 - "$apk" <<'PY' || die "the APK packages non-64-bit ABIs (abiFilters in android/app/build.gradle.kts)"
import sys, zipfile
abis = {n.split("/")[1] for n in zipfile.ZipFile(sys.argv[1]).namelist() if n.startswith("lib/") and n.count("/") >= 2}
bad = " ".join(sorted(abis - {"arm64-v8a", "x86_64"}))
if bad:
    sys.exit(f"non-64-bit ABIs: {bad}")
PY
ok "64-bit ABIs only"
