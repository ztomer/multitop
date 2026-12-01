"""Each coverage exclusion names one tracked file, and the comment names exactly those files (MON.COVEXCLUDESTALE).

tools/coverage_check.sh hands its --ignore regex to `cargo llvm-cov report --ignore-filename-regex`,
which searches it in every source path. Unanchored basenames over-matched there: `spawn\\.rs` hid four
files where its comment named one, `sys\\.rs` also hid agent/src/proc_sys.rs, `enclave\\.rs` both
vault enclave files, `main\\.rs` agent's entry beside multitop's, and `sparkline\\.rs` matched no file
at all. Every hidden line is a line no floor judges, so each alternative must hit exactly one
tracked file, and the reasons block above it must name exactly the same set of paths.
"""

from __future__ import annotations

import re
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "tools" / "coverage_check.sh"
# The reasons block lists `#   <path> -- reason`; a path entry is a repo-relative .rs path.
_REASON_PATH = re.compile(r"^#   (\S+\.rs)\s")


def _ignore_regex() -> str:
    m = re.search(r"--ignore '([^']+)'", SCRIPT.read_text(encoding="utf-8"))
    if m is None:
        msg = f"no --ignore '...' in {SCRIPT}"
        raise AssertionError(msg)
    return m.group(1)


def _alternatives(regex: str) -> list[str]:
    # The anchored shape is `(^|/)(a|b|...)$`; a bare `a|b|...` is read as its alternatives so the
    # tests below name what each one over- or under-matches rather than only "not anchored".
    inner = re.fullmatch(r"\(\^\|/\)\((.+)\)\$", regex)
    return (inner.group(1) if inner else regex).split("|")


def _tracked_sources() -> list[str]:
    out = subprocess.run(
        ["git", "ls-files", "*.rs"],  # noqa: S607 -- the checkout's own git, as every repo test uses it
        cwd=ROOT,
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        check=True,
    )
    return out.stdout.split()


def test_each_ignore_alternative_hides_exactly_one_tracked_file() -> None:
    files = _tracked_sources()
    wrong = {}
    for alt in _alternatives(_ignore_regex()):
        rx = re.compile(f"(^|/)({alt})$")
        # llvm-cov sees absolute paths: search under a leading directory, as it would.
        hits = [f for f in files if rx.search(f"/abs/checkout/{f}")]
        if len(hits) != 1:
            wrong[alt] = hits
    if wrong:
        msg = f"ignore alternatives not matching exactly one tracked file: {wrong}"
        raise AssertionError(msg)


def test_whole_regex_hides_only_the_named_files() -> None:
    rx = re.compile(_ignore_regex())
    named = {alt.replace("\\.", ".") for alt in _alternatives(_ignore_regex())}
    hidden = {f for f in _tracked_sources() if rx.search(f"/abs/checkout/{f}")}
    if hidden != named:
        msg = f"regex hides {sorted(hidden - named)} beyond its names, misses {sorted(named - hidden)}"
        raise AssertionError(msg)


def test_reasons_block_names_exactly_the_ignored_files() -> None:
    named = {m.group(1) for line in SCRIPT.read_text(encoding="utf-8").splitlines() if (m := _REASON_PATH.match(line))}
    ignored = {alt.replace("\\.", ".") for alt in _alternatives(_ignore_regex())}
    if named != ignored:
        msg = f"reasons without an exclude: {sorted(named - ignored)}; "
        msg += f"excludes without a reason: {sorted(ignored - named)}"
        raise AssertionError(msg)
