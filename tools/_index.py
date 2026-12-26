"""The files of the git index, for the checkers that search every tracked file."""

from __future__ import annotations

import shutil
import subprocess

# git by absolute path, resolved once.
GIT = shutil.which("git") or "/usr/bin/git"


def tracked_files(*, binary: bool = False) -> list[tuple[str, str]]:
    """Every file in the index, read from the index: what a commit would carry.

    A file with a NUL byte is left out unless `binary` asks for it too.
    """
    # `git ls-files` names the indexed blobs and one `git cat-file --batch`
    # reads them all; the index is the subject of this check.
    listing = subprocess.run(  # noqa: S603 - fixed git argv
        [GIT, "ls-files", "-z", "-s"], capture_output=True, check=True, stdin=subprocess.DEVNULL
    ).stdout
    entries: list[tuple[str, str]] = []
    for raw in listing.split(b"\0"):
        if not raw:
            continue
        meta, path = raw.split(b"\t", 1)
        mode, sha, _stage = meta.split()
        if mode == b"160000":  # a submodule: no blob here
            continue
        entries.append((sha.decode(), path.decode("utf-8")))
    batch = subprocess.run(  # noqa: S603 - fixed git argv
        [GIT, "cat-file", "--batch"],
        input="".join(f"{sha}\n" for sha, _ in entries).encode(),
        capture_output=True,
        check=True,
    ).stdout
    files: list[tuple[str, str]] = []
    pos = 0
    for _sha, path in entries:
        header_end = batch.index(b"\n", pos)
        size = int(batch[pos:header_end].split()[2])
        data = batch[header_end + 1 : header_end + 1 + size]
        pos = header_end + 1 + size + 1
        if binary or b"\0" not in data:
            files.append((path, data.decode("utf-8", errors="replace")))
    return files
