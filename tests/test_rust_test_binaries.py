"""One integration test binary per crate, plus the files that must run alone (MON.SPAWNTESTBINS).

Cargo builds every `tests/*.rs` and every `tests/*/main.rs` as a test binary of its own: one
link and one process start per file. 91 such files made `cargo test` start 91 integration
binaries, so each crate now holds its integration tests as modules of `tests/it/main.rs`.

A file stays its own binary only when sharing a process would change what it measures or
what its neighbours see: it sets an environment variable other tests read, signals its own
pid, installs a global allocator, or re-runs its own executable. Each one is named below
with that reason; an entry that is no longer a binary of its own fails, so the list only
shrinks with the tree. A module file under `tests/it/` that `main.rs` does not declare is
never compiled, so its tests would silently stop running: that fails too.
"""

from __future__ import annotations

import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CRATES = ("agent", "multitop", "vault")
FOLDED = "it"

#: tests/<target> -> why it cannot share the folded binary's process.
STANDALONE: dict[str, str] = {
    "crates/agent/tests/rss_bound_test.rs": (
        "a counting #[global_allocator] and /proc/self RSS: every other test's allocations would count"
    ),
    "crates/multitop/tests/exec_stop_remote_test.rs": (
        "sets MULTITOP_AGENT_EXE to a relay, which tests/common's seam sets to this build's multitop"
    ),
    "crates/multitop/tests/config_panel_e2e": "sets MULTITOP_SSH_CONFIG for the whole process",
    "crates/multitop/tests/upgrade_loop_remote_e2e.rs": "sets MULTITOP_E2E_MARKER for the whole process",
    "crates/multitop/tests/history_spill_isolation_test.rs": (
        "re-runs its own binary and reads history_store's process-wide spill directory"
    ),
    "crates/multitop/tests/event_loop_e2e": "sends SIGUSR2 to its own pid and re-runs its own binary",
    "crates/multitop/tests/event_loop_coverage": "sends signals to its own pid",
    "crates/multitop/tests/render_views.rs": (
        "tools/capture_ui.sh runs it by name, and its frames read the process-wide palette_store"
    ),
}

_MOD = re.compile(r"^\s*(?:pub(?:\(\w+\))?\s+)?mod\s+(\w+)\s*;", re.MULTILINE)


def targets(root: Path, crate: str) -> list[str]:
    """Each integration test target cargo discovers in `crate`, as a repo-relative path."""
    tests = root / "crates" / crate / "tests"
    found = []
    for p in sorted(tests.iterdir()) if tests.is_dir() else []:
        if (p.is_file() and p.suffix == ".rs") or (p.is_dir() and (p / "main.rs").is_file()):
            found.append(p.relative_to(root).as_posix())
    return found


#: What a test inside the shared process may not do: each changes state every
#: other module in the binary reads (MON.SPAWNTESTBINS, Neon's adversarial read).
_MUTATORS = re.compile(
    r"env::set_var\(|env::remove_var\(|set_current_dir\(|current_exe\(|global_allocator"
    r"|panic::set_hook\(|panic::take_hook\(|libc::(?:signal|sigaction|setrlimit|umask|dup2)\("
)
#: A signal sent to this very process: `kill` within three lines before its own pid.
_KILL = re.compile(r"\"kill\b|kill -")
#: (path, what) -> why it is safe in the shared process.
SHARED_OK: dict[tuple[str, str], str] = {
    ("crates/multitop/tests/common/mod.rs", "env::set_var("): (
        "under a Once, to the one value every module wants (this build's multitop), before any spawn"
    ),
}


def _modules_of(dir_root: Path) -> set[str]:
    return set(_MOD.findall(dir_root.read_text(encoding="utf-8")))


def _orphans(root: Path, owner: Path) -> list[str]:
    """Module files beside `owner` (a main.rs or mod.rs) that it never declares, at any depth."""
    out = []
    declared = _modules_of(owner)
    for p in sorted(owner.parent.iterdir()):
        name = p.name.removesuffix(".rs")
        if p.is_file() and p.suffix == ".rs" and p.name not in ("main.rs", "mod.rs"):
            if name not in declared:
                out.append(f"{p.relative_to(root).as_posix()}: never declared `mod {name};`, so it never runs")
        elif p.is_dir() and (p / "mod.rs").is_file():
            if name not in declared:
                out.append(f"{p.relative_to(root).as_posix()}: never declared `mod {name};`, so it never runs")
            else:
                out.extend(_orphans(root, p / "mod.rs"))
    return out


def _mutations(root: Path, path: Path, shared_ok: dict[tuple[str, str], str]) -> list[str]:
    rel = path.relative_to(root).as_posix()
    lines = path.read_text(encoding="utf-8").splitlines()
    out = []
    for n, line in enumerate(lines, 1):
        hits = [m.group(0) for m in _MUTATORS.finditer(line)]
        if "process::id()" in line and any(_KILL.search(x) for x in lines[max(0, n - 4) : n]):
            hits.append("a signal to its own pid")
        out.extend(
            f"{rel}:{n}: `{hit}` changes the process every module of the folded binary shares; "
            "make it a standalone binary with its reason"
            for hit in hits
            if (rel, hit) not in shared_ok
        )
    return out


def violations(
    root: Path, standalone: dict[str, str], shared_ok: dict[tuple[str, str], str] | None = None
) -> list[str]:
    shared_ok = SHARED_OK if shared_ok is None else shared_ok
    out = []
    seen = set()
    for crate in CRATES:
        folded = f"crates/{crate}/tests/{FOLDED}"
        manifest = root / "crates" / crate / "Cargo.toml"
        if manifest.is_file() and re.search(r"^\s*(\[\[test\]\]|autotests\s*=)", manifest.read_text(), re.MULTILINE):
            out.append(
                f"crates/{crate}/Cargo.toml: a [[test]] table or autotests key makes targets this scan cannot see"
            )
        for target in targets(root, crate):
            seen.add(target)
            if target != folded and target not in standalone:
                out.append(f"{target}: a test binary of its own; make it a module of {folded}/main.rs")
        it = root / folded
        if not (it / "main.rs").is_file():
            continue
        out.extend(_orphans(root, it / "main.rs"))
        shared = [*sorted(it.rglob("*.rs")), *sorted((root / "crates" / crate / "tests" / "common").glob("*.rs"))]
        for path in shared:
            out.extend(_mutations(root, path, shared_ok))
    out.extend(
        f"{stale}: listed as standalone but is no test binary of its own; drop the entry"
        for stale in sorted(set(standalone) - seen)
    )
    return out


def _require(ok: bool, what: object) -> None:
    if not ok:
        raise AssertionError(what)


#: A reason this short is a placeholder, not a reason.
_MIN_REASON = 20


def test_each_crate_has_one_folded_binary_plus_the_named_exceptions() -> None:
    found = violations(ROOT, STANDALONE)
    _require(found == [], found)


def test_every_exception_names_its_reason() -> None:
    _require(all(len(why) > _MIN_REASON for why in STANDALONE.values()), STANDALONE)


def _tree(tmp: Path, files: dict[str, str]) -> Path:
    for rel, text in files.items():
        p = tmp / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text, encoding="utf-8")
    return tmp


def test_the_check_sees_a_new_binary_an_orphan_module_and_a_stale_entry(tmp_path: Path) -> None:
    root = _tree(
        tmp_path,
        {
            "crates/agent/tests/it/main.rs": "mod a;\n",
            "crates/agent/tests/it/a.rs": "",
            "crates/agent/tests/it/orphan.rs": "",
            "crates/agent/tests/new_test.rs": "",
            "crates/vault/tests/dir_test/main.rs": "",
            "crates/vault/tests/helpers/mod.rs": "",
        },
    )
    found = violations(root, {"crates/multitop/tests/gone.rs": "a reason long enough to pass"})
    want = [
        "crates/agent/tests/new_test.rs: a test binary of its own; make it a module of crates/agent/tests/it/main.rs",
        "crates/agent/tests/it/orphan.rs: never declared `mod orphan;`, so it never runs",
        "crates/vault/tests/dir_test: a test binary of its own; make it a module of crates/vault/tests/it/main.rs",
        "crates/multitop/tests/gone.rs: listed as standalone but is no test binary of its own; drop the entry",
    ]
    _require(found == want, found)


def test_a_folded_tree_with_its_exceptions_is_clean(tmp_path: Path) -> None:
    root = _tree(
        tmp_path,
        {
            "crates/agent/tests/it/main.rs": '#[path = "../common/mod.rs"]\nmod common;\nmod a;\nmod b;\n',
            "crates/agent/tests/it/a.rs": "",
            "crates/agent/tests/it/b/mod.rs": "",
            "crates/agent/tests/common/mod.rs": "",
            "crates/agent/tests/alone.rs": "",
        },
    )
    found = violations(root, {"crates/agent/tests/alone.rs": "a reason long enough to pass"})
    _require(found == [], found)


def test_the_check_sees_nested_orphans_manifest_targets_and_process_mutators(tmp_path: Path) -> None:
    root = _tree(
        tmp_path,
        {
            "crates/multitop/Cargo.toml": '[package]\nname = "x"\n\n[[test]]\nname = "extra"\npath = "t/x.rs"\n',
            "crates/multitop/tests/it/main.rs": "mod dir;\nmod env;\nmod sig;\n",
            "crates/multitop/tests/it/dir/mod.rs": "mod wired;\n",
            "crates/multitop/tests/it/dir/wired.rs": "",
            "crates/multitop/tests/it/dir/forgotten.rs": "",
            "crates/multitop/tests/it/env.rs": 'fn f() {\n    std::env::set_var("X", "1");\n}\n',
            "crates/multitop/tests/it/sig.rs": (
                'fn f() {\n    Command::new("sh")\n        .arg("-c")\n'
                '        .arg(format!("kill -USR2 {}", std::process::id()));\n}\n'
            ),
            "crates/multitop/tests/common/mod.rs": 'fn g() {\n    std::env::set_var("SEAM", "v");\n}\n',
        },
    )
    allowed = {("crates/multitop/tests/common/mod.rs", "env::set_var("): "one value, under a Once"}
    found = [v.split(" changes")[0] for v in violations(root, {}, allowed)]
    want = [
        "crates/multitop/Cargo.toml: a [[test]] table or autotests key makes targets this scan cannot see",
        "crates/multitop/tests/it/dir/forgotten.rs: never declared `mod forgotten;`, so it never runs",
        "crates/multitop/tests/it/env.rs:2: `env::set_var(`",
        "crates/multitop/tests/it/sig.rs:4: `a signal to its own pid`",
    ]
    _require(found == want, found)
    # Without the allowance the shared helper's set_var is named too.
    bare = violations(root, {}, {})
    _require(any(v.startswith("crates/multitop/tests/common/mod.rs:2:") for v in bare), bare)
