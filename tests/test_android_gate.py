"""tools/android_gate.sh refuses what it must, in both directions, on one machine.

The build-host policy (house rule: macOS is Apple silicon only, Linux is x86_64
or aarch64, 32-bit never) is a hard failure, never an arch fallback that builds
anyway; MONITOR_ANDROID_BUILD_OS/ARCH stand in for uname so the reject AND the
accept side are both exercised here. And a host without the Android SDK gets a
red gate that says how to install it -- never a silent skip.
"""

import json
import os
import shutil
import signal
import subprocess
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[1]
GATE = ROOT / "tools" / "android_gate.sh"


def _goh() -> str:
    for candidate in (
        os.environ.get("GOH_DIR"),
        ROOT / ".gates_of_heck",
        Path.home() / ".local" / "share" / "goh" / "root",
    ):
        if candidate and (Path(candidate) / "tui" / "lib.sh").is_file():
            return str(candidate)
    raise AssertionError("no gates_of_heck checkout (GOH_DIR) -- the gate sources its tui/lib.sh")


def _proc(
    argv: list[str], env: dict[str, str] | None = None, timeout: int = 60, cwd: Path = ROOT
) -> subprocess.CompletedProcess:
    return subprocess.run(
        argv,
        cwd=cwd,
        env=env,
        capture_output=True,
        text=True,
        stdin=subprocess.DEVNULL,
        timeout=timeout,
        check=False,
    )


def _run(*args: str, **env: str) -> subprocess.CompletedProcess:
    return _proc(["bash", str(GATE), *args], {**os.environ, "GOH_DIR": _goh(), "NO_COLOR": "1", **env})


@pytest.mark.parametrize("os_name,arch", [("Darwin", "arm64"), ("Linux", "x86_64"), ("Linux", "aarch64")])
def test_a_supported_build_host_is_accepted(os_name, arch):
    proc = _run("--check-host", MONITOR_ANDROID_BUILD_OS=os_name, MONITOR_ANDROID_BUILD_ARCH=arch)
    assert proc.returncode == 0, proc.stdout + proc.stderr


@pytest.mark.parametrize(
    "os_name,arch",
    [
        ("Darwin", "x86_64"),  # Intel Mac: dropped
        ("Linux", "i686"),  # 32-bit: never
        ("Linux", "armv7l"),  # 32-bit: never
        ("MINGW64_NT-10.0", "x86_64"),
        ("FreeBSD", "amd64"),
    ],
)
def test_an_unsupported_build_host_fails_hard(os_name, arch):
    proc = _run("--check-host", MONITOR_ANDROID_BUILD_OS=os_name, MONITOR_ANDROID_BUILD_ARCH=arch)
    assert proc.returncode != 0
    assert f"unsupported build host {os_name}/{arch}" in proc.stdout + proc.stderr


def test_a_missing_sdk_is_a_red_gate_that_says_how_to_install_it(tmp_path):
    proc = _run(
        ANDROID_HOME=str(tmp_path / "no-sdk"),
        ANDROID_SDK_ROOT="",
        MONITOR_ANDROID_BUILD_OS="Linux",
        MONITOR_ANDROID_BUILD_ARCH="x86_64",
    )
    out = proc.stdout + proc.stderr
    assert proc.returncode != 0, out
    assert "no Android SDK" in out
    assert "sdkmanager" in out


def test_the_coverage_floor_is_one_whole_number_and_the_roadmap_records_it():
    floor = (ROOT / "tools" / "android_coverage_floor.txt").read_text().strip()
    assert floor.isdigit(), f"tools/android_coverage_floor.txt must hold one whole number, found {floor!r}"
    roadmap = (ROOT / "docs" / "roadmap.md").read_text()
    assert f"a Kotlin coverage floor of {floor}%" in roadmap, (
        "docs/roadmap.md's rulings do not record the floor in tools/android_coverage_floor.txt"
    )


# The end-to-end test's multitop (MON.ANDROIDGATEGUARD). The gate names the
# binary ServeEndToEndTest drives; that binary must be a test build, whose
# real kill, journal and renice refuse (crates/multitop/src/tasks/process_runner.rs,
# pinned by crates/multitop/tests/it/no_real_process_action_test.rs). Which
# features a build carries is read where cargo states it: the
# compiler-artifact line of --message-format=json.

_FAKE_CARGO = """#!/bin/sh
if [ "$1" = metadata ]; then
    printf '%s\\n' '{meta}'
    exit 0
fi
printf '%s\\n' "$*" >"$(dirname "$0")/argv"
printf '%s\\n' '{line}'
"""


def _check(ok: object, msg: str) -> None:
    if not ok:
        raise AssertionError(msg)


def _fake_cargo(tmp_path: Path, features: list[str]) -> Path:
    exe = tmp_path / "multitop"
    exe.write_text("#!/bin/sh\n")
    exe.chmod(0o755)
    line = {
        "reason": "compiler-artifact",
        "target": {"name": "multitop", "kind": ["bin"]},
        "features": features,
        "executable": str(exe),
    }
    cargo = tmp_path / "cargo"
    meta = {"target_directory": "/w/target", "build_directory": "/cache/w"}
    cargo.write_text(_FAKE_CARGO.format(line=json.dumps(line), meta=json.dumps(meta)))
    cargo.chmod(0o755)
    return cargo


def test_the_end_to_end_binary_is_built_with_the_test_suite_guard(tmp_path):
    cargo = _fake_cargo(tmp_path, ["test-suite"])
    proc = _run("--e2e-binary", MONITOR_ANDROID_CARGO=str(cargo))
    _check(proc.returncode == 0, proc.stdout + proc.stderr)
    _check(proc.stdout.strip().splitlines()[-1] == str(tmp_path / "multitop"), proc.stdout)
    argv = (tmp_path / "argv").read_text().split()
    _check(argv[argv.index("--features") + 1] == "test-suite", str(argv))
    # Its own target dir: the guarded binary never replaces target/debug/multitop, which a person
    # runs by hand and the pytest step drives. The everyday build's profile and build dir, so its
    # libraries are not compiled a second time (MON.ONEBUILDSET).
    _check(argv[argv.index("--target-dir") + 1] == "/w/target/android-e2e", str(argv))
    _check(argv[argv.index("--config") + 1] == 'build.build-dir="/cache/w"', str(argv))
    _check("--profile" not in argv and "--release" not in argv, str(argv))


def test_a_planted_unguarded_end_to_end_binary_is_refused(tmp_path):
    # A build that came back without the feature -- a real kill would act.
    cargo = _fake_cargo(tmp_path, [])
    proc = _run("--e2e-binary", MONITOR_ANDROID_CARGO=str(cargo))
    out = proc.stdout + proc.stderr
    _check(proc.returncode != 0, out)
    _check("without the test-suite feature" in out, out)
    _check(str(tmp_path / "multitop") not in proc.stdout, out)


# A workspace of monitor's shape, small enough to build with the real cargo: `multitop` prints
# whether it carries the guard, and its library stands for the 240 the real one links.
_SMALL_WORKSPACE = {
    "Cargo.toml": '[workspace]\nresolver = "2"\nmembers = ["multitop", "library"]\n',
    "library/Cargo.toml": '[package]\nname = "library"\nversion = "0.1.0"\nedition = "2021"\n',
    "library/src/lib.rs": 'pub const GUARDED: &str = "guarded";\n',
    "multitop/Cargo.toml": (
        '[package]\nname = "multitop"\nversion = "0.1.0"\nedition = "2021"\n'
        '[dependencies]\nlibrary = { path = "../library" }\n[features]\ntest-suite = []\n'
    ),
    "multitop/src/main.rs": (
        'fn main() {\n    println!("{}", if cfg!(feature = "test-suite") { library::GUARDED } else { "plain" });\n}\n'
    ),
}

# The real cargo, its build output kept beside this file. `halfway` ends the script that asked, with
# the signal nothing can clean up after, once cargo has written the guarded program.
_STOPPING_CARGO = """#!/bin/sh
[ "$1" = build ] || exec '{cargo}' "$@"
'{cargo}' "$@" >"$0.out"
code=$?
{halfway}
cat "$0.out"
exit $code
"""


@pytest.mark.parametrize("stopped", [True, False])
def test_the_everyday_program_is_never_the_guarded_one(tmp_path, stopped):
    """Before, during and after the guarded build, target/debug/multitop is the file `cargo build`
    wrote, and the guarded build compiles no library of its own (MON.ONEBUILDSET)."""
    real = shutil.which("cargo")
    _check(real, "no cargo on PATH")
    tree = tmp_path / "tree"
    for name, text in _SMALL_WORKSPACE.items():
        path = tree / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
    cargo = tmp_path / "cargo"
    cargo.write_text(_STOPPING_CARGO.format(cargo=real, halfway="kill -9 $PPID" if stopped else ""))
    cargo.chmod(0o755)
    env = {k: v for k, v in os.environ.items() if k not in ("CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR")}
    env |= {"CARGO_BUILD_BUILD_DIR": str(tmp_path / "build"), "MONITOR_ANDROID_CARGO": str(cargo)}

    def run(*argv: str) -> subprocess.CompletedProcess:
        return _proc(list(argv), env, timeout=300, cwd=tree)

    built = run(str(real), "build", "-p", "multitop")
    _check(built.returncode == 0, built.stderr)
    everyday = tree / "target" / "debug" / "multitop"
    before = (everyday.stat().st_ino, everyday.stat().st_mtime_ns, everyday.read_bytes())

    guarded = run(sys.executable, str(ROOT / "tools" / "android_e2e_binary.py"))
    _check((guarded.returncode == -signal.SIGKILL) == stopped, guarded.stdout + guarded.stderr)
    made = [json.loads(line) for line in Path(f"{cargo}.out").read_text().splitlines()]
    fresh = {m["target"]["name"]: m["fresh"] for m in made if m["reason"] == "compiler-artifact"}
    _check(fresh == {"library": True, "multitop": False}, str(fresh))

    after = (everyday.stat().st_ino, everyday.stat().st_mtime_ns, everyday.read_bytes())
    _check(after == before, "the guarded build replaced target/debug/multitop")
    _check(run(str(everyday)).stdout == "plain\n", "target/debug/multitop is the guarded build")
    if not stopped:
        _check(run(guarded.stdout.strip()).stdout == "guarded\n", guarded.stdout)


def test_the_plain_build_build_sh_makes_has_no_test_suite_feature():
    # build.sh's host build is `cargo build -p multitop $CARGO_PROFILE_FLAG`:
    # features are resolved before the profile, so the plain build (made just
    # before this suite by the pytest step) states the set build.sh ships.
    build_sh = (ROOT / "build.sh").read_text()
    _check("cargo build -p multitop $CARGO_PROFILE_FLAG\n" in build_sh, "build.sh's host build changed")
    cargo = shutil.which("cargo")
    _check(cargo, "no cargo on PATH")
    # Nothing to wait on but the cached plain build; a cold tree builds it here.
    proc = _proc([str(cargo), "build", "-p", "multitop", "--message-format=json"], timeout=1200)
    _check(proc.returncode == 0, proc.stderr[-2000:])
    bins = [
        m
        for m in map(json.loads, proc.stdout.splitlines())
        if m.get("reason") == "compiler-artifact" and m["target"]["name"] == "multitop" and m.get("executable")
    ]
    _check(bins, proc.stdout[-2000:])
    features = [m["features"] for m in bins]
    _check(all("test-suite" not in f for f in features), str(features))


def test_the_host_is_read_in_process_and_spelled_as_uname_spells_it():
    """No override: the gate names this host as `uname -s`/`uname -m` would (os.uname here),
    from bash's $OSTYPE/$HOSTTYPE, never a `uname` started per value (MON.GATESHVALUES)."""
    env = {k: v for k, v in os.environ.items() if not k.startswith("MONITOR_ANDROID_BUILD_")}
    proc = _proc(["bash", str(GATE), "--check-host"], {**env, "GOH_DIR": _goh(), "NO_COLOR": "1"})
    u = os.uname()
    out = proc.stdout + proc.stderr
    _check(proc.returncode == 0, out)
    _check(f"build host {u.sysname}/{u.machine}" in out, out)


# A failed Kotlin compilation is named (MON.KOTLIN25). Kotlin 2.5.0's plugin prints only "warnings found
# and -Werror specified" under --warning-mode=all; the warning itself is printed in summary mode alone.
_FAKE_GRADLEW = """#!/bin/sh
case "$*" in
    *--warning-mode=summary*) ;;
    *) exit 1 ;;
esac
echo '> Task :app:compileDebugUnitTestKotlin FAILED'
echo 'e: file:///x/PinnedTlsTest.kt:111:17 Unused return value'
exit 1
"""


@pytest.mark.parametrize("kotlin_failed", [True, False])
def test_a_failed_kotlin_compilation_names_its_findings(tmp_path, kotlin_failed):
    gradlew = tmp_path / "gradlew"
    gradlew.write_text(_FAKE_GRADLEW)
    gradlew.chmod(0o755)
    log = tmp_path / "gradle.log"
    head = "  Kotlin compiler error\n    warnings found and -Werror specified\n" if kotlin_failed else ""
    log.write_text(head + "BUILD FAILED in 2m 3s\n")
    proc = _run("--name-kotlin-findings", str(log), MONITOR_ANDROID_GRADLEW=str(gradlew))
    _check(proc.returncode == 0, proc.stdout + proc.stderr)
    named = "e: file:///x/PinnedTlsTest.kt:111:17 Unused return value" in proc.stderr
    _check(named == kotlin_failed, proc.stdout + proc.stderr)
    _check("> Task" not in proc.stderr, proc.stderr)
