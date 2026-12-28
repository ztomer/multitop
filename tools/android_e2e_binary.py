"""Build the Android end-to-end test's multitop and print its path (tools/android_gate.sh).

The end-to-end test (ServeEndToEndTest) drives the REAL `multitop --serve` over
pinned TLS, so the gate builds it and names it. It is a test build (MON.ANDROIDGATEGUARD): the
`test-suite` feature makes a real kill, journal or renice refuse. It is the dev build with that
one feature, so it compiles this package again and no library: cargo is given the everyday build's
own build dir, and a target dir of its own, `<target>/android-e2e`, the only place it writes a
program. target/debug/multitop, which a person runs by hand, is therefore never the guarded one,
also when this is stopped halfway (MON.ONEBUILDSET). Both directories are what `cargo metadata`
says they are, and the build dir goes in as `--config`, not as a CARGO_ variable: those are part of
sccache's key. The path and the features come from cargo itself, and a build cargo reports without
the feature is refused. MONITOR_ANDROID_CARGO stands in for cargo, so the refusal is testable. One
process for the value, where the gate's shell once piped cargo into a `python3 -c` inside a
substitution (MON.GATESHVALUES, SP6).
"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys


def _cargo() -> str:
    name = os.environ.get("MONITOR_ANDROID_CARGO") or "cargo"
    path = name if "/" in name else shutil.which(name)
    if not path:
        sys.exit(f"no {name} on PATH")
    return path


def _everyday_dirs(cargo: str) -> tuple[str, str]:
    """The target dir and the build dir an everyday `cargo build` of this workspace uses."""
    argv = [cargo, "metadata", "--no-deps", "--format-version", "1"]
    proc = subprocess.run(argv, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, text=True, check=False)  # noqa: S603 -- a resolved cargo, a fixed argv
    if proc.returncode != 0:
        sys.exit(proc.returncode)
    meta = json.loads(proc.stdout)
    return meta["target_directory"], meta["build_directory"]


def main() -> int:
    cargo = _cargo()
    target_dir, build_dir = _everyday_dirs(cargo)
    argv = [
        cargo,
        "build",
        "-p",
        "multitop",
        "--target-dir",
        os.path.join(target_dir, "android-e2e"),
        "--config",
        f"build.build-dir={json.dumps(build_dir)}",
        "--features",
        "test-suite",
        "--message-format=json-render-diagnostics",
    ]
    proc = subprocess.run(argv, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, text=True, check=False)  # noqa: S603 -- a resolved cargo, a fixed argv
    exe = None
    for line in proc.stdout.splitlines():
        m = json.loads(line)
        if m.get("reason") == "compiler-artifact" and m["target"]["name"] == "multitop" and m.get("executable"):
            exe, features = m["executable"], m.get("features", [])
            if "test-suite" not in features:
                sys.exit(
                    f"cargo built {exe} without the test-suite feature (features: {features}): "
                    "its real kill, journal and renice would act"
                )
    if proc.returncode != 0:
        return proc.returncode
    if exe:
        print(exe)
    return 0


if __name__ == "__main__":
    sys.exit(main())
