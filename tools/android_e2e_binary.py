"""Build the Android end-to-end test's multitop and print its path (tools/android_gate.sh).

The end-to-end test (ServeEndToEndTest, ROADMAP A2.5) drives the REAL `multitop --serve` over
pinned TLS, so the gate builds it and names it. It is a test build (MON.ANDROIDGATEGUARD): the
`test-suite` feature makes a real kill, journal or renice refuse, and the build's own `e2e`
profile keeps it out of target/debug/multitop, which a person runs by hand. The path and the
features come from cargo itself (the build dir is per machine, never target/), and a build cargo
reports without the feature is refused. MONITOR_ANDROID_CARGO stands in for cargo, so the refusal
is testable. One process for the value, where the gate's shell once piped cargo into a
`python3 -c` inside a substitution (MON.GATESHVALUES, SP6).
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


def main() -> int:
    argv = [
        _cargo(),
        "build",
        "-p",
        "multitop",
        "--profile",
        "e2e",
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
