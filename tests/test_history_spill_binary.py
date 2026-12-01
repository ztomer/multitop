"""The binary spills its history cache; nothing else can (MON.SPILLPROOF).

MON.TESTREALCACHE keeps `history_store`'s spill off in the library until the binary's `main` calls
`enable_spill()`, so no test process reaches the user's cache. That left one call that no test
read: deleting it from main.rs failed nothing, and multitop would silently stop saving history.

This runs the built binary in a terminal with HOME at a fresh directory and the keychain mock off
(the gate's .gatesrc turns it on, which would keep the spill off by design), watches a local panel,
and waits for the panel's history file to appear under that HOME.
"""

import glob
import os
import shlex
import shutil
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from tmux_harness import TmuxSession, find_binary, stale_reason

#: One local panel: 127.0.0.1 runs the embedded agent in-process, so no ssh and no host.
CONFIG = """
[[servers]]
host = "127.0.0.1"
port = 22
user = "test"
"""


class SpillFromTheBinary(unittest.TestCase):
    def test_the_binary_writes_its_history_under_home(self):
        binary = find_binary()
        if binary is None:
            self.skipTest("no multitop binary in this build tree (cargo build, or set MULTITOP_BIN)")
        if (stale := stale_reason(binary)) and not os.environ.get("MULTITOP_BIN"):
            raise AssertionError(stale)
        if not shutil.which("tmux"):
            self.skipTest("tmux is not installed")
        home = tempfile.mkdtemp(prefix="multitop-spill-")
        self.addCleanup(shutil.rmtree, home, True)
        config = os.path.join(home, "config.toml")
        with open(config, "w", encoding="utf-8") as handle:
            handle.write(CONFIG)
        spilled = os.path.join(home, ".cache", "multitop", "history", "*.zst")
        # On the app's own command line, so the tmux server's environment cannot override it.
        app = TmuxSession(binary, config, tag="spill")
        app.launch_prefix = f"env -u MULTITOP_MOCK_KEYCHAIN HOME={shlex.quote(home)} "
        with app:
            app.wait_for(
                lambda: glob.glob(spilled),
                what=f"a history file under {os.path.dirname(spilled)} (main's enable_spill)",
            )


if __name__ == "__main__":
    unittest.main()
