"""Collection for tests/: the live suites only on the literal MULTITOP_LIVE=1 (tests/live_select.py)."""

import os

from tests import live_select

collect_ignore_glob = live_select.live_ignores(os.environ)
