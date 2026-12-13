"""`make test-ignored` names what to set before it runs anything (MON.IGNOREDTESTSRED).

The target runs every `#[ignore]`d Rust test, and the live ssh ones need
MULTITOP_TEST_SSH_HOST. Unset, the run built the workspace and then failed test by
test deep inside the suite, so `make test-all` exited 2 with the reason buried
among unrelated output. The guard refuses up front, naming the variable; set, it
hands over to cargo. Both directions run the real Makefile against a stub `cargo`
on PATH, so no workspace is built and no host is touched.
"""

import os
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def _make(tmp_path: Path, host: str | None) -> subprocess.CompletedProcess:
    stubs = tmp_path / "bin"
    stubs.mkdir()
    log = tmp_path / "cargo.log"
    (stubs / "cargo").write_text(f'#!/bin/sh\necho "$@" >> "{log}"\n')
    (stubs / "cargo").chmod(0o755)
    env = {k: v for k, v in os.environ.items() if k != "MULTITOP_TEST_SSH_HOST"}
    env["PATH"] = f"{stubs}:{env.get('PATH', '')}"
    if host is not None:
        env["MULTITOP_TEST_SSH_HOST"] = host
    return subprocess.run(  # noqa: S603 -- the repo's own Makefile, a fixed argv
        ["make", "-s", "-C", str(ROOT), "test-ignored"],  # noqa: S607 -- make from PATH, as a developer runs it
        env=env,
        capture_output=True,
        text=True,
        stdin=subprocess.DEVNULL,
        timeout=60,
        check=False,
    )


class TestIgnoredTarget(unittest.TestCase):
    def setUp(self) -> None:
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name)

    def test_an_unset_host_fails_naming_the_variable_and_runs_nothing(self) -> None:
        proc = _make(self.tmp, None)
        self.assertNotEqual(proc.returncode, 0, proc.stdout)
        self.assertIn("MULTITOP_TEST_SSH_HOST", proc.stderr)
        self.assertFalse((self.tmp / "cargo.log").exists(), "cargo ran with no host to test against")

    def test_a_set_host_runs_the_ignored_tests(self) -> None:
        proc = _make(self.tmp, "storage")
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertEqual(
            (self.tmp / "cargo.log").read_text().splitlines(),
            [
                "test --workspace",
                "test --workspace --lib --bins --tests -- --ignored --test-threads=1",
            ],
        )
