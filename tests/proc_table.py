"""The process table for the e2e harness, read in process (tests/tmux_harness.py, MON.SPAWNGRACESITES)."""

from __future__ import annotations

import ctypes
import os
import sys
from pathlib import Path

# The process table, read in process (no `ps` started per question: spawn rule SP2). macOS asks
# libproc, Linux reads /proc. A `ps` on PATH was once a replacement that rejected `-p`; this
# reads the kernel's answer with no program between.
_LIBPROC = ctypes.CDLL("/usr/lib/libproc.dylib") if sys.platform == "darwin" else None
_PROC_PPID_ONLY = 6


def exe_of(pid: int) -> str:
    """`pid`'s executable path, or "" when it is gone or not ours to read."""
    if _LIBPROC is not None:
        buf = ctypes.create_string_buffer(4096)
        n = _LIBPROC.proc_pidpath(pid, buf, ctypes.sizeof(buf))
        return buf.value.decode(errors="replace") if n > 0 else ""
    try:
        return os.readlink(f"/proc/{pid}/exe")
    except OSError:
        return ""


def children_of(parent: int) -> list[int]:
    """The pids whose parent is `parent`."""
    if _LIBPROC is not None:
        buf = (ctypes.c_int * 8192)()
        n = _LIBPROC.proc_listpids(_PROC_PPID_ONLY, parent, buf, ctypes.sizeof(buf))
        return [pid for pid in buf[: max(n, 0) // ctypes.sizeof(ctypes.c_int)] if pid > 0]
    kids = []
    for entry in os.listdir("/proc"):
        if not entry.isdigit():
            continue
        try:
            stat = Path(f"/proc/{entry}/stat").read_text()
        except OSError:
            continue
        fields = stat[stat.rfind(")") + 2 :].split()
        if len(fields) > 1 and fields[1] == str(parent):
            kids.append(int(entry))
    return kids
