"""The graph history lives in memory only, and the files it once had are deleted (MON.HISTORYSAVE).

Until 2026-12-22 the binary rewrote `~/.cache/multitop/history/<host>.zst` at every 2 s sample and
drew it back at the next start with nothing to mark the gap. This runs the built binary in a
terminal with HOME at a fresh directory that already holds such a file and the keychain mock off
(under the mock a start leaves the cache alone), and reads three things: the folder goes, the
graph counts only this run's samples, and no sample writes a file back.
"""

import json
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

#: What the last release left: forty samples, in the plain JSON it could still read.
SAVED = json.dumps({"cpu": {"samples": [97.0] * 40}, **{name: {"samples": []} for name in ("mem", "rx", "tx", "mhz")}})


class HistoryStaysInMemory(unittest.TestCase):
    def test_a_start_deletes_the_saved_history_and_no_sample_writes_one(self):
        binary = find_binary()
        if binary is None:
            self.skipTest("no multitop binary in this build tree (cargo build, or set MULTITOP_BIN)")
        if (stale := stale_reason(binary)) and not os.environ.get("MULTITOP_BIN"):
            raise AssertionError(stale)
        if not shutil.which("tmux"):
            self.skipTest("tmux is not installed")
        home = tempfile.mkdtemp(prefix="multitop-history-")
        self.addCleanup(shutil.rmtree, home, True)
        config = os.path.join(home, "config.toml")
        with open(config, "w", encoding="utf-8") as handle:
            handle.write(CONFIG)
        saved = os.path.join(home, ".cache", "multitop", "history")
        os.makedirs(saved)
        with open(os.path.join(saved, "127_0_0_1.zst"), "w", encoding="utf-8") as handle:
            handle.write(SAVED)
        # On the app's own command line, so the tmux server's environment cannot override it.
        app = TmuxSession(binary, config, tag="history")
        app.launch_prefix = f"env -u MULTITOP_MOCK_KEYCHAIN HOME={shlex.quote(home)} "
        with app:
            app.wait_for(
                lambda: not os.path.exists(saved),
                what="the old history folder to be deleted at the start",
            )
            app.send("G")
            # Counted from one: a start that had read the saved file would say 41 and up.
            app.wait_for_screen(" 3 samples")
            self.assertFalse(os.path.exists(saved), "a sample wrote the history back to the disk")


if __name__ == "__main__":
    unittest.main()
