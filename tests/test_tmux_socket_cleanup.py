"""MON.TMUXSOCKLEAK: a tmux server the harness starts leaves no socket file.

`tmux kill-server` ends the server and leaves its socket behind (probed
2026-12-01 on tmux from Homebrew), and a test run that is killed never reaches
teardown at all: 139 dead `/tmp/multitop-tmux-*.sock` files had piled up. Each
case runs a real tmux server, because the socket file is the subject; each
socket sits where the harness puts its own (/tmp), not in a temp dir, because a unix socket's path
is capped near 104 bytes and macOS's per-user temp directory is half of that.
"""

import os
import shutil
import signal
import socket
import sys
import time
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from tmux_harness import TmuxSession
from tmux_sockets import WATCH_INTERVAL, remove_dead_sockets

#: Where the harness puts its sockets.
SOCKET_DIR = os.path.dirname(TmuxSession("unused", "unused").sock)

#: A pane that holds the server open without the app: these cases test the
#: server's socket, not multitop.
IDLE = "sleep 300"


def gone_within(path, seconds):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        if not os.path.exists(path):
            return True
        time.sleep(0.05)
    return False


def dead_socket(path):
    """A unix socket file no server listens on: bound, then closed."""
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.bind(path)
    s.close()
    return path


def serve_then_wait(write_fd):
    """The forked child's whole life: a session, its socket path told to the
    parent, then a wait to be killed. Never returns into the test runner."""
    try:
        session = TmuxSession("unused", "unused", tag="sockleak-killed")
        session._serve(IDLE)
        os.write(write_fd, session.sock.encode() + b"\n")
        time.sleep(300)
    finally:
        os._exit(1)


@unittest.skipIf(shutil.which("tmux") is None, "no tmux on PATH")
class SocketCleanup(unittest.TestCase):
    def setUp(self):
        self.prefix = f"{SOCKET_DIR}/multitop-tmux-{os.getpid()}-sockleak"
        self.addCleanup(self._sweep_own)

    def _sweep_own(self):
        for suffix in ("dead", "live", "plain"):
            path = f"{self.prefix}-{suffix}.sock"
            if os.path.exists(path):
                os.unlink(path)

    def test_a_session_torn_down_normally_leaves_no_socket(self):
        session = TmuxSession("unused", "unused", tag="sockleak-normal")
        session._serve(IDLE)
        self.assertTrue(os.path.exists(session.sock), "the server is up: its socket exists")
        session.kill()
        self.assertFalse(os.path.exists(session.sock))

    def test_a_killed_test_process_leaves_no_socket(self):
        read_fd, write_fd = os.pipe()
        pid = os.fork()
        if pid == 0:
            os.close(read_fd)
            serve_then_wait(write_fd)
        os.close(write_fd)
        with os.fdopen(read_fd) as told:
            sock = told.readline().strip()
        try:
            self.assertTrue(sock and os.path.exists(sock), "the child's server is up")
        finally:
            # SIGKILL: no teardown, no atexit, no finally in the child runs.
            os.kill(pid, signal.SIGKILL)
            os.waitpid(pid, 0)
        self.assertTrue(
            gone_within(sock, WATCH_INTERVAL * 5 + 5),
            f"{sock} outlived the killed process that owned it",
        )

    def test_starting_a_server_removes_dead_sockets_and_keeps_live_ones(self):
        dead = dead_socket(f"{self.prefix}-dead.sock")
        live = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        live.bind(f"{self.prefix}-live.sock")
        live.listen(1)
        self.addCleanup(live.close)
        session = TmuxSession("unused", "unused", tag="sockleak-sweep")
        self.addCleanup(session.kill)
        session._serve(IDLE)
        self.assertFalse(os.path.exists(dead), "a dead server's socket goes at the next start")
        self.assertTrue(os.path.exists(f"{self.prefix}-live.sock"), "a live socket is a running run's: kept")

    def test_remove_dead_sockets_leaves_what_is_not_a_socket(self):
        plain = f"{self.prefix}-plain.sock"
        with open(plain, "w", encoding="utf-8"):
            pass
        dead = dead_socket(f"{self.prefix}-dead.sock")
        remove_dead_sockets(f"{self.prefix}-*.sock")
        self.assertTrue(os.path.exists(plain), "not a socket: not the harness's to remove")
        self.assertFalse(os.path.exists(dead))


if __name__ == "__main__":
    unittest.main()
