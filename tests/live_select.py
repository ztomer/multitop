"""Which test files a run collects: the live suites only on the literal opt-in.

A live suite talks to real hosts for minutes. It is never collected by a bare
`pytest tests/` (the gate, the hook, CI), so it is neither a pass nor a skip
there; `make test-all` sets MULTITOP_LIVE=1 and runs it, and there a missing
prerequisite is an error (MON.TAUDLIVEINERT). The name alone holds a file back:
a second `test_*_live.py` needs no edit here.
"""

LIVE_FILES = "test_*_live.py"


def opted_in(environ):
    return environ.get("MULTITOP_LIVE") == "1"


def live_ignores(environ):
    """The collect_ignore_glob patterns for this environment."""
    return [] if opted_in(environ) else [LIVE_FILES]
