"""The tmux socket files the e2e harness leaves, and how none are left.

`tmux kill-server` ends a server and leaves its socket file behind (probed
2026-12-01, tmux from Homebrew), and a test process that is killed never
reaches its teardown at all: 139 dead `/tmp/multitop-tmux-*.sock` files had
piled up by then (MON.TMUXSOCKLEAK). Three measures, one for each way out:

- `TmuxSession.kill` unlinks the socket after it ends the server;
- each server runs a `watcher` window that unlinks the socket when tmux hangs
  it up, and ends the server itself once the test process is gone, so a
  SIGKILLed run leaves nothing either;
- every session start removes the dead sockets earlier runs left
  (`remove_dead_sockets`), for whatever got past both.
"""

import contextlib
import glob
import os
import shlex
import socket
import stat

#: How often a watcher asks whether its test process still exists, in seconds.
WATCH_INTERVAL = 1


def unlink_quietly(path):
    with contextlib.suppress(FileNotFoundError):
        os.remove(path)


def watcher(owner_pid, sock):
    """A `sh -c` script for a tmux window of the server on `sock`.

    While `owner_pid` lives it sleeps; once it is gone it ends the server. Either
    way out -- that, or `kill-server` from the harness -- tmux hangs the window
    up, and the trap unlinks the socket the server leaves behind.
    """
    q = shlex.quote(sock)
    return (
        f"trap 'rm -f {q}; exit 0' HUP TERM; "
        f"while kill -0 {owner_pid} 2>/dev/null; do sleep {WATCH_INTERVAL}; done; "
        f"tmux -S {q} kill-server"
    )


def remove_dead_sockets(pattern):
    """Unlink each socket matching `pattern` that no server listens on.

    Dead is what a connect says: refused means the server that bound the file
    is gone. A live socket is another run's, running now, and is kept; a file
    that is not a socket is not this harness's and is never touched.
    """
    for path in glob.glob(pattern):
        try:
            if not stat.S_ISSOCK(os.lstat(path).st_mode):
                continue
        except FileNotFoundError:
            continue
        probe = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        try:
            probe.connect(path)
        except ConnectionRefusedError:
            unlink_quietly(path)
        except OSError:
            pass
        finally:
            probe.close()
