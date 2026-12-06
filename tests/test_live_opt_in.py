"""The live exec suite is selected only where someone runs it on purpose, and then it runs.

tests/test_exec_live.py talks to three real hosts over SSH for about three and a
half minutes. The push gate used to collect it with MULTITOP_LIVE=1 and then skip
all nine tests whenever the cross-built agents were missing, which was every push
(MON.TAUDLIVEINERT): a gate step that claims a suite it never runs. These pin the
two halves of the fix, with no network and no child process:

* a bare `pytest tests/` (the gate, the hook, CI) does not collect the live suite
  at all, so it shows up as neither a pass nor a skip;
* opted in (MULTITOP_LIVE=1, as `make test-all` sets it), a missing agent, an
  unreachable host or an empty host list is an error, never a skip.
"""

import fnmatch
import importlib.util
import os
import re
import unittest
from unittest import mock

from tests import live_select, test_exec_live

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)


def ignored(environ, name):
    return any(fnmatch.fnmatch(name, pattern) for pattern in live_select.live_ignores(environ))


class Selection(unittest.TestCase):
    def test_a_bare_run_does_not_collect_the_live_suite(self):
        self.assertTrue(ignored({}, "test_exec_live.py"))

    def test_only_the_literal_opt_in_collects_it(self):
        self.assertFalse(ignored({"MULTITOP_LIVE": "1"}, "test_exec_live.py"))
        for value in ("", "0", "no", "true"):
            with self.subTest(value=value):
                self.assertTrue(ignored({"MULTITOP_LIVE": value}, "test_exec_live.py"))

    def test_a_second_live_file_is_held_back_by_its_name_alone(self):
        self.assertTrue(ignored({}, "test_upgrade_live.py"))
        self.assertFalse(ignored({}, "test_live_opt_in.py"))


class ConftestWiring(unittest.TestCase):
    def test_conftest_ignores_what_live_select_names(self):
        spec = importlib.util.spec_from_file_location("_live_conftest_probe", os.path.join(HERE, "conftest.py"))
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        self.assertEqual(module.collect_ignore_glob, live_select.live_ignores(os.environ))


class Preflight(unittest.TestCase):
    HOSTS = (("u@a", "x86_64"), ("u@b", "aarch64"))

    def test_everything_present_is_no_problem(self):
        self.assertEqual(test_exec_live.preflight(self.HOSTS, lambda arch: "/agent", lambda target: True), [])

    def test_a_missing_agent_is_a_problem(self):
        problems = test_exec_live.preflight(
            self.HOSTS, lambda arch: None if arch == "aarch64" else "/agent", lambda target: True
        )
        self.assertEqual(len(problems), 1)
        self.assertIn("aarch64", problems[0])

    def test_an_unreachable_host_is_a_problem(self):
        problems = test_exec_live.preflight(self.HOSTS, lambda arch: "/agent", lambda target: target != "u@b")
        self.assertEqual(len(problems), 1)
        self.assertIn("u@b", problems[0])

    def test_no_hosts_is_a_problem(self):
        self.assertNotEqual(test_exec_live.preflight([], lambda arch: "/agent", lambda target: True), [])


class SetUpClassFailsInsteadOfSkipping(unittest.TestCase):
    def setUp(self):
        cls = test_exec_live.LiveExecChannel
        self.addCleanup(setattr, cls, "prepared", list(cls.prepared))

    def test_opted_in_with_no_agent_raises(self):
        with (
            mock.patch.dict(os.environ, {"MULTITOP_LIVE": "1", "MULTITOP_LIVE_HOSTS": "u@a:x86_64"}),
            mock.patch.object(test_exec_live, "agent_for", lambda arch: None),
            mock.patch.object(test_exec_live, "reachable", lambda target: True),
            mock.patch.object(test_exec_live.shutil, "which", lambda name: "/usr/bin/" + name),
            self.assertRaises(AssertionError) as caught,
        ):
            test_exec_live.LiveExecChannel.setUpClass()
        self.assertIn("./build.sh", str(caught.exception))
        self.assertFalse(hasattr(test_exec_live.LiveExecChannel, "skip_reason"))

    def test_named_without_the_opt_in_raises(self):
        env = {k: v for k, v in os.environ.items() if k != "MULTITOP_LIVE"}
        with mock.patch.dict(os.environ, env, clear=True), self.assertRaises(AssertionError) as caught:
            test_exec_live.LiveExecChannel.setUpClass()
        self.assertIn("make test-all", str(caught.exception))


class WhereItRuns(unittest.TestCase):
    def test_the_gate_pytest_step_cannot_select_it(self):
        with open(os.path.join(ROOT, ".gatesrc"), encoding="utf-8") as fh:
            steps = re.search(r"^GOH_CI_STEPS='([^']*)'", fh.read(), re.MULTILINE).group(1).split(":")
        pytest_steps = [s for s in steps if "pytest" in s]
        self.assertEqual(len(pytest_steps), 1, pytest_steps)
        self.assertNotIn("MULTITOP_LIVE=1", pytest_steps[0])
        self.assertIn("env -u MULTITOP_LIVE", pytest_steps[0])

    def test_make_test_all_builds_the_agents_then_runs_it(self):
        with open(os.path.join(ROOT, "Makefile"), encoding="utf-8") as fh:
            makefile = fh.read()
        prerequisites = re.search(r"^test-all:([^#\n]*)", makefile, re.MULTILINE).group(1).split()
        self.assertIn("test-live", prerequisites)
        recipe = re.search(r"^test-live:.*\n((?:\t.*\n)+)", makefile, re.MULTILINE).group(1)
        lines = [line.strip() for line in recipe.splitlines()]
        build = next(i for i, line in enumerate(lines) if line.startswith("./build.sh"))
        live = next(i for i, line in enumerate(lines) if line.startswith("MULTITOP_LIVE=1 "))
        self.assertLess(build, live)
        # It discovers exactly the files the gate holds back, so none is in neither.
        self.assertIn(f"-p '{live_select.LIVE_FILES}'", lines[live])


if __name__ == "__main__":
    unittest.main()
