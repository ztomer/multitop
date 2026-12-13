#!/usr/bin/env bash
# android_lint_upstream.sh -- the upgrade window's Android check (MON.ANDROIDLINTNEWER).
#
# .gatesrc GOH_UPGRADE_STEPS: goh's local_ci runs it only on the upgrade lane's branch
# (lane-upgrade.*), where versions move (loop.db rules.upgrade_window). The push gate keeps lint's
# newer-release ids informational (android/lint_upstream_ids.txt) and only prints them; this runs
# lint afresh and fails naming every one, so the upgrade lane takes the newer release.
#
# A newer release is found only online: lint skips a version lookup it cannot make and reports
# nothing. So the registries are probed first, and an unreachable one is a refusal, never a clean
# result; lint runs with no build cache, every task re-run, and its own cache in a fresh
# ANDROID_USER_HOME, so neither Gradle nor lint replays an older answer.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
GOH="${GOH_DIR:-${GOH:-$HOME/.local/share/goh/root}}"
# shellcheck source=/dev/null # goh's tui/lib.sh: outside this repo; gates_of_heck lints it
. "$GOH/tui/lib.sh"

section "android: newer upstream releases (the upgrade window)"
sdk="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"
[ -n "$sdk" ] || [[ "$OSTYPE" != darwin* ]] || sdk="$HOME/Library/Android/sdk"
[ -n "$sdk" ] && [ -d "$sdk" ] || die "no Android SDK: export ANDROID_HOME=<sdk dir> (tools/android_gate.sh says how to install it)"
export ANDROID_HOME="$sdk"
for url in https://dl.google.com/android/maven2/master-index.xml \
    https://repo1.maven.org/maven2/org/json/json/maven-metadata.xml \
    https://services.gradle.org/versions/current \
    https://plugins.gradle.org/m2/org/jlleitschuh/gradle/ktlint/org.jlleitschuh.gradle.ktlint.gradle.plugin/maven-metadata.xml; do
    curl -fsS --max-time 20 -o /dev/null "$url" </dev/null ||
        die "cannot reach $url: lint would report no newer release without asking; nothing is judged"
done
ok "Google Maven, Maven Central, services.gradle.org and the Gradle Plugin Portal answer"

# Lint judges AGP, Gradle and libraries but no other Gradle plugin (MON.GRADLEPLUGINVERS): every
# plugin the build's plugin lock resolves is held to its newest stable release here. Lint still
# runs after a finding, so the lane sees every stale version at once.
stale_plugin=0
python3 tools/android_plugin_versions.py || stale_plugin=1

report=android/app/build/reports/lint-results-debug.xml
rm -f "$report"
user_home="$(mktemp -d "${TMPDIR:-/tmp}/lint-upstream.XXXXXX")"
log="$user_home/gradle.log"
trap 'rm -rf "$user_home"' EXIT
if ! (cd android && ANDROID_USER_HOME="$user_home" ./gradlew --no-daemon --console=plain \
    --no-build-cache --rerun-tasks lintDebug) >"$log" 2>&1 </dev/null; then
    tail -40 "$log" >&2
    die "lint failed before it could judge the versions"
fi
python3 tools/android_lint_upstream.py --report "$report" --strict ||
    die "a newer release is out: take it in this upgrade lane (one commit per bump)"
[ "$stale_plugin" = 0 ] ||
    die "a Gradle plugin is behind its newest stable release: take it in this upgrade lane, then ./gradlew buildEnvironment --write-locks"
ok "every Android dependency, Gradle plugin, AGP and Gradle are the newest releases"
