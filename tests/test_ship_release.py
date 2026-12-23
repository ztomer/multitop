"""`tools/ship_release.sh` is the release kit `goh ship` drives (MON.SHIPKIT, 2026-11-13).

monitor tagged releases (v0.69.7) and declared no `GOH_SHIP_RELEASE`, so `goh ship` refused it and
agents fell back to a bare `git push` with no tag and no install. `release.sh` cannot be the kit on
its own: it refuses unless the version bump and the CHANGELOG stanza are already committed, and
`goh ship` decides the number. The kit is the front half it lacks: write the version into the
workspace manifest and both lockfiles, cut the stanza from Unreleased, commit, then `./release.sh`
(which installs before it pushes, because the push gate compares the installed binary).

The cases run the REAL script in a throwaway repository whose `release.sh` is a recorder.
"""

from __future__ import annotations

import fcntl
import hashlib
import json
import os
import re
import shutil
import stat
import subprocess
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
KIT = REPO / "tools" / "ship_release.sh"
TITLER = REPO / "tools" / "release_title.py"
GATESRC = REPO / ".gatesrc"

_HOME_GOH = Path.home() / ".local" / "share" / "goh" / "root"
_ENV_GOH = Path(os.environ.get("GOH_DIR", ""))
GOH = _ENV_GOH if (_ENV_GOH / "gates" / "python.sh").is_file() else _HOME_GOH

MANIFEST = """[workspace]
members = ["crates/agent"]

[workspace.package]
version = "{v}"
edition = "2021"
"""

LOCK = """version = 4

[[package]]
name = "multitop"
version = "{v}"

[[package]]
name = "multitop-agent"
version = "{v}"

[[package]]
name = "multitop-testassert"
version = "{v}"

[[package]]
name = "multitop-vault"
version = "0.21.0"

[[package]]
name = "serde"
version = "{v}"
source = "registry+https://github.com/rust-lang/crates.io-index"
"""

FUZZ_LOCK = """version = 4

[[package]]
name = "multitop"
version = "{v}"

[[package]]
name = "multitop-agent"
version = "{v}"
"""

CHANGELOG = """# Changelog

## Unreleased

### Fixed
- The thing that was wrong is right now, so a release has something to say.

## v0.1.0 — the first _(2026-01-01)_

### Added
- It exists.
"""

BUILDER = """#!/usr/bin/env bash
# What the real ./build.sh must see: the bumped manifest, and no release commit yet.
{ grep -m1 '^version = ' Cargo.toml; git log -1 --format=%s; } > tools/.build-saw
[ ! -f tools/.build-fails ]
"""

RECORDER = """#!/usr/bin/env bash
echo "$@" > "$(dirname "$0")/tools/.release-args"
"""

# The Unreleased of nothing, and an Unreleased whose stanza is already cut by hand.
EMPTY_UNRELEASED = CHANGELOG.replace(
    "### Fixed\n- The thing that was wrong is right now, so a release has something to say.\n\n", ""
)
HAND_CUT = CHANGELOG.replace(
    "## Unreleased\n", "## Unreleased\n\n## v0.1.1 — by hand _(2026-01-02)_\n- x.\n", 1
).replace("### Fixed\n- The thing that was wrong is right now, so a release has something to say.\n", "")


def _run(cwd: Path, *argv: str, env: dict[str, str] | None = None, check: bool = True) -> subprocess.CompletedProcess:
    # A hook that runs this suite binds git to ITS repository (GIT_DIR, GIT_INDEX_FILE ...), and a
    # release's push gate carries that release's own title (GOH_SHIP_SUMMARY): drop both.
    full = {k: v for k, v in os.environ.items() if not k.startswith(("GIT_", "GOH_SHIP_"))}
    full |= {"GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@t", "GIT_COMMITTER_NAME": "t"}
    full |= {"GIT_COMMITTER_EMAIL": "t@t", "GOH_DIR": str(GOH), **(env or {})}
    done = subprocess.run(  # noqa: S603
        list(argv), cwd=cwd, env=full, capture_output=True, text=True, stdin=subprocess.DEVNULL, check=False
    )
    if check:
        assert done.returncode == 0, f"{argv}: {done.stdout}\n{done.stderr}"  # noqa: S101
    return done


def _seed_files(repo: Path, changelog: str) -> None:
    (repo / "tools").mkdir(parents=True)
    (repo / "fuzz").mkdir()
    shutil.copy(KIT, repo / "tools" / "ship_release.sh")
    shutil.copy(TITLER, repo / "tools" / "release_title.py")
    (repo / "release.sh").write_text(RECORDER)
    (repo / "release.sh").chmod(0o755)
    (repo / "build.sh").write_text(BUILDER)
    (repo / "build.sh").chmod(0o755)
    (repo / "Cargo.toml").write_text(MANIFEST.format(v="0.1.0"))
    (repo / "Cargo.lock").write_text(LOCK.format(v="0.1.0"))
    (repo / "fuzz" / "Cargo.lock").write_text(FUZZ_LOCK.format(v="0.1.0"))
    (repo / "CHANGELOG.md").write_text(changelog)


def _variants() -> tuple[str, ...]:
    """Every CHANGELOG a case seeds its repository with; the template holds one commit of each."""
    return (CHANGELOG, EMPTY_UNRELEASED, HAND_CUT, FEATURED, PROSE_ONLY, UNTITLED_STANZA)


def _template_key() -> str:
    h = hashlib.sha256()
    for part in (KIT.read_bytes(), TITLER.read_bytes(), RECORDER, BUILDER, MANIFEST, LOCK, FUZZ_LOCK, *_variants()):
        h.update(part if isinstance(part, bytes) else part.encode())
        h.update(b"\0")
    return h.hexdigest()[:16]


def _build_template(root: Path) -> None:
    """The one fixture build of a run (MON.SPAWNRELEASEFIXTURE): `repo/` is the seed commit, tagged
    v0.1.0, with the default CHANGELOG; each other CHANGELOG is a commit on top of it (one
    fast-import) with its own index (`idx/N`), so a case swaps its ref, index and file in process."""
    repo = root / "repo"
    _seed_files(repo, CHANGELOG)
    git = ("git", "-c", "maintenance.auto=false", "-c", "commit.gpgsign=false")
    _run(repo, "git", "init", "-q", "-b", "main")
    _run(repo, *git, "add", "-A")
    _run(repo, *git, "commit", "-q", "-m", "seed", "--no-verify")
    _run(repo, *git, "tag", "-a", "v0.1.0", "-m", "v0.1.0")
    seed = (repo / ".git" / "refs" / "heads" / "main").read_text().strip()
    stream = []
    for n, text in enumerate(_variants()[1:], 1):
        data = text.encode()
        stream += [
            f"commit refs/variants/{n}\ncommitter t <t@t> 0 +0000\ndata 4\nseed\nfrom {seed}\n".encode(),
            f"M 100644 inline CHANGELOG.md\ndata {len(data)}\n".encode() + data + b"\n\n",
        ]
    stream.append(b"done\n")
    full = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
    subprocess.run(
        ["git", "fast-import", "--quiet", "--done"],  # noqa: S607
        cwd=repo, env=full, input=b"".join(stream), capture_output=True, check=True,
    )  # fmt: skip
    (root / "idx").mkdir()
    shas = {}
    for n in range(1, len(_variants())):
        ref = f"refs/variants/{n}"
        shas[n] = (repo / ".git" / ref).read_text().strip()
        _run(repo, "git", "read-tree", f"--index-output={root / 'idx' / str(n)}", ref)
    (root / "shas.json").write_text(json.dumps(shas))


def _template(tmp: Path) -> Path:
    """The run's template, built once behind a lock: xdist's workers share the run's base dir."""
    base = tmp.parent.parent if os.environ.get("PYTEST_XDIST_WORKER") else tmp.parent
    root = base / f"ship-release-template-{_template_key()}"
    with (base / "ship-release-template.lock").open("w") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if not (root / "done").exists():
            shutil.rmtree(root, ignore_errors=True)
            _build_template(root)
            (root / "done").write_text("")
    return root


_UNSEEDED = "seed the template with this CHANGELOG: add it to _variants()"


def _fixture(tmp: Path, *, changelog: str = CHANGELOG) -> Path:
    """A repository of its own for one case: the template's copy, on the commit of `changelog`. The
    copy holds no path of the template (no origin, alternates, worktrees or hooks name it)."""
    variants = _variants()
    if changelog not in variants:
        raise AssertionError(_UNSEEDED)
    root = _template(tmp)
    repo = tmp / "repo"
    shutil.copytree(root / "repo", repo, symlinks=True)
    n = variants.index(changelog)
    if n:
        sha = json.loads((root / "shas.json").read_text())[str(n)]
        (repo / ".git" / "refs" / "heads" / "main").write_text(sha + "\n")
        shutil.copyfile(root / "idx" / str(n), repo / ".git" / "index")
        (repo / "CHANGELOG.md").write_text(changelog)
    return repo


def _kit(repo: Path, version: str, summary: str = "", check: bool = False) -> subprocess.CompletedProcess:
    env = {}
    if summary:
        env["GOH_SHIP_SUMMARY"] = summary
    return _run(repo, "bash", "tools/ship_release.sh", version, env=env, check=check)


def _versions(path: Path) -> dict[str, str]:
    return dict(re.findall(r'name = "([^"]+)"\nversion = "([^"]+)"', path.read_text()))


def test_the_bump_reaches_the_manifest_and_both_lockfiles(tmp_path: Path) -> None:
    repo = _fixture(tmp_path)
    done = _kit(repo, "0.1.1", "A fix that ships")
    assert done.returncode == 0, done.stdout + done.stderr  # noqa: S101
    assert 'version = "0.1.1"' in (repo / "Cargo.toml").read_text()  # noqa: S101
    lock = _versions(repo / "Cargo.lock")
    assert [lock[n] for n in ("multitop", "multitop-agent", "multitop-testassert")] == ["0.1.1"] * 3  # noqa: S101
    assert lock["multitop-vault"] == "0.21.0", "the vault has its own version"  # noqa: S101
    assert lock["serde"] == "0.1.0", "a registry crate that happens to share the number is not ours"  # noqa: S101
    fuzz = _versions(repo / "fuzz" / "Cargo.lock")
    assert fuzz == {"multitop": "0.1.1", "multitop-agent": "0.1.1"}  # noqa: S101


def test_the_stanza_is_cut_committed_and_release_sh_runs_on_that_commit(tmp_path: Path) -> None:
    repo = _fixture(tmp_path)
    done = _kit(repo, "v0.1.1", "A fix that ships")
    assert done.returncode == 0, done.stdout + done.stderr  # noqa: S101
    log = (repo / "CHANGELOG.md").read_text()
    assert re.search(r"^## v0\.1\.1 — A fix that ships ", log, re.MULTILINE), log  # noqa: S101
    assert "## Unreleased\n\n## v0.1.1" in log, "Unreleased is left empty above the new stanza"  # noqa: S101
    assert (repo / "tools" / ".release-args").read_text().strip() == "v0.1.1"  # noqa: S101
    head = _run(repo, "git", "log", "-1", "--format=%s").stdout.strip()
    assert head.startswith("release v0.1.1: "), head  # noqa: S101
    assert _run(repo, "git", "status", "--porcelain", "--untracked-files=no").stdout == ""  # noqa: S101
    changed = _run(repo, "git", "show", "--name-only", "--format=", "HEAD").stdout.split()
    assert sorted(changed) == ["CHANGELOG.md", "Cargo.lock", "Cargo.toml", "fuzz/Cargo.lock"]  # noqa: S101


def test_a_dirty_tree_is_refused_before_anything_moves(tmp_path: Path) -> None:
    repo = _fixture(tmp_path)
    (repo / "Cargo.toml").write_text((repo / "Cargo.toml").read_text() + "\n# edit\n")
    done = _kit(repo, "0.1.1")
    assert done.returncode != 0  # noqa: S101
    assert "uncommitted" in done.stdout + done.stderr  # noqa: S101
    assert not (repo / "tools" / ".release-args").exists(), "release.sh must not run"  # noqa: S101


def test_a_tree_that_already_declares_another_new_version_is_refused_untouched(tmp_path: Path) -> None:
    repo = _fixture(tmp_path)
    _run(repo, "sed", "-i.bak", 's/^version = "0.1.0"/version = "0.3.0"/', "Cargo.toml")
    (repo / "Cargo.toml.bak").unlink()
    _run(repo, "git", "-c", "commit.gpgsign=false", "commit", "-q", "-am", "bump", "--no-verify")
    done = _kit(repo, "0.1.1")
    assert done.returncode != 0  # noqa: S101
    assert "goh ship --version 0.3.0" in done.stdout + done.stderr  # noqa: S101
    assert 'version = "0.3.0"' in (repo / "Cargo.toml").read_text()  # noqa: S101
    assert not (repo / "tools" / ".release-args").exists()  # noqa: S101


def test_an_empty_unreleased_refuses_and_leaves_the_checkout_as_it_was(tmp_path: Path) -> None:
    repo = _fixture(tmp_path, changelog=EMPTY_UNRELEASED)
    done = _kit(repo, "0.1.1")
    assert done.returncode != 0  # noqa: S101
    assert _run(repo, "git", "status", "--porcelain", "--untracked-files=no").stdout == ""  # noqa: S101
    assert 'version = "0.1.0"' in (repo / "Cargo.toml").read_text(), "the bump is rolled back"  # noqa: S101
    assert _versions(repo / "Cargo.lock")["multitop"] == "0.1.0"  # noqa: S101
    assert not (repo / "tools" / ".release-args").exists()  # noqa: S101


def test_an_already_bumped_tree_with_its_stanza_goes_straight_to_release_sh(tmp_path: Path) -> None:
    repo = _fixture(tmp_path, changelog=HAND_CUT)
    _run(repo, "sed", "-i.bak", 's/^version = "0.1.0"/version = "0.1.1"/', "Cargo.toml")
    (repo / "Cargo.toml.bak").unlink()
    _run(repo, "git", "-c", "commit.gpgsign=false", "commit", "-q", "-am", "bump", "--no-verify")
    before = _run(repo, "git", "rev-parse", "HEAD").stdout
    done = _kit(repo, "0.1.1")
    assert done.returncode == 0, done.stdout + done.stderr  # noqa: S101
    assert _run(repo, "git", "rev-parse", "HEAD").stdout == before, "no second commit"  # noqa: S101
    assert (repo / "tools" / ".release-args").read_text().strip() == "v0.1.1"  # noqa: S101


def test_the_agents_are_rebuilt_at_the_new_version_before_the_release_commit(tmp_path: Path) -> None:
    """The first ship died in the release commit's gate: check_agent_version.py refuses musl agents
    built from the old number, and the kit bumped the version without ever calling ./build.sh."""
    repo = _fixture(tmp_path)
    done = _kit(repo, "0.1.1")
    assert done.returncode == 0, done.stdout + done.stderr  # noqa: S101
    saw = (repo / "tools" / ".build-saw").read_text().splitlines()
    assert saw == ['version = "0.1.1"', "seed"], saw  # noqa: S101


def test_a_failed_agent_build_commits_nothing_and_leaves_the_checkout_as_it_was(tmp_path: Path) -> None:
    repo = _fixture(tmp_path)
    (repo / "tools" / ".build-fails").write_text("")
    done = _kit(repo, "0.1.1")
    assert done.returncode != 0  # noqa: S101
    assert "build.sh failed" in done.stdout + done.stderr  # noqa: S101
    assert _run(repo, "git", "status", "--porcelain", "--untracked-files=no").stdout == ""  # noqa: S101
    assert not (repo / "tools" / ".release-args").exists()  # noqa: S101


def test_a_refused_release_commit_leaves_nothing_staged(tmp_path: Path) -> None:
    """`git checkout -- FILE` restores from the INDEX: after the hooks refused the commit it kept the
    staged bump, and the re-ship found a tree that already declared the new version."""
    repo = _fixture(tmp_path)
    hook = repo / ".git" / "hooks" / "pre-commit"
    hook.write_text("#!/bin/sh\necho refused >&2\nexit 1\n")
    hook.chmod(0o755)
    done = _kit(repo, "0.1.1")
    assert done.returncode != 0  # noqa: S101
    assert _run(repo, "git", "status", "--porcelain", "--untracked-files=no").stdout == ""  # noqa: S101
    assert _run(repo, "git", "diff", "--cached", "--name-only").stdout == ""  # noqa: S101
    assert 'version = "0.1.0"' in (repo / "Cargo.toml").read_text()  # noqa: S101


# -- the title names what the release ships (MON.SHIPTITLEWRONG) ----------------------------------
#
# v0.70.0 was titled "the AVX-512 scalar multiplication advisory": its Unreleased held prose sections
# under `### Kind — headline (ID)` and ONE list item, an old advisory note, so the cut's "first
# entry" was the one thing the release did not ship. v0.70.1, with no list item at all, came out as
# a bare `## v0.70.1` and the commit `release v0.70.1: release`.

FEATURED = """# Changelog

## Unreleased

### Added — the exporter writes every panel to CSV (MON.EXPORTCSV)

A panel's rows can be written to a CSV file from the command line.

### Security — a dependency moved past an advisory (MON.OLDADVISORY)
- The AVX-512 scalar multiplication advisory covers code this build never runs.

## v0.1.0 — the first _(2026-01-01)_

### Added
- It exists.
"""

PROSE_ONLY = FEATURED.replace("### Security — a dependency moved past an advisory (MON.OLDADVISORY)\n", "").replace(
    "- The AVX-512 scalar multiplication advisory covers code this build never runs.\n", ""
)
UNTITLED_STANZA = FEATURED.replace("## Unreleased\n", "## Unreleased\n\n## v0.1.1\n", 1)


def test_the_title_names_the_releases_own_headline_not_an_unrelated_older_entry(tmp_path: Path) -> None:
    repo = _fixture(tmp_path, changelog=FEATURED)
    done = _kit(repo, "0.1.1")
    assert done.returncode == 0, done.stdout + done.stderr  # noqa: S101
    head = _run(repo, "git", "log", "-1", "--format=%s").stdout.strip()
    stanza = re.search(r"^## v0\.1\.1 .*$", (repo / "CHANGELOG.md").read_text(), re.MULTILINE)
    for said in (head, stanza[0] if stanza else ""):
        assert "the exporter writes every panel to CSV" in said, said  # noqa: S101
        assert "AVX" not in said, said  # noqa: S101


def test_the_title_of_the_release_running_this_suite_never_reaches_a_fixture(tmp_path: Path, monkeypatch) -> None:
    """v0.72.0's own push gate ran these cases under its title, and two fixtures took it."""
    monkeypatch.setenv("GOH_SHIP_SUMMARY", "the title of a real release")
    repo = _fixture(tmp_path, changelog=FEATURED)
    done = _kit(repo, "0.1.1")
    assert done.returncode == 0, done.stdout + done.stderr  # noqa: S101
    head = _run(repo, "git", "log", "-1", "--format=%s").stdout.strip()
    assert head.startswith("release v0.1.1: the exporter writes every panel to CSV"), head  # noqa: S101


def test_an_unreleased_of_prose_sections_only_is_titled_from_its_headlines(tmp_path: Path) -> None:
    repo = _fixture(tmp_path, changelog=PROSE_ONLY)
    done = _kit(repo, "0.1.1")
    assert done.returncode == 0, done.stdout + done.stderr  # noqa: S101
    head = _run(repo, "git", "log", "-1", "--format=%s").stdout.strip()
    assert head == "release v0.1.1: the exporter writes every panel to CSV", head  # noqa: S101


def test_a_generic_summary_gives_way_to_the_releases_own_headline(tmp_path: Path) -> None:
    repo = _fixture(tmp_path, changelog=FEATURED)
    done = _kit(repo, "0.1.1", "release")
    assert done.returncode == 0, done.stdout + done.stderr  # noqa: S101
    head = _run(repo, "git", "log", "-1", "--format=%s").stdout.strip()
    assert head.startswith("release v0.1.1: the exporter writes every panel to CSV"), head  # noqa: S101


def test_a_hand_written_stanza_with_no_title_is_refused_and_nothing_is_committed(tmp_path: Path) -> None:
    repo = _fixture(tmp_path, changelog=UNTITLED_STANZA)
    before = _run(repo, "git", "rev-parse", "HEAD").stdout
    done = _kit(repo, "0.1.1")
    assert done.returncode != 0, done.stdout + done.stderr  # noqa: S101
    assert "no title" in done.stdout + done.stderr  # noqa: S101
    assert _run(repo, "git", "rev-parse", "HEAD").stdout == before  # noqa: S101
    assert _run(repo, "git", "status", "--porcelain", "--untracked-files=no").stdout == ""  # noqa: S101
    assert not (repo / "tools" / ".release-args").exists()  # noqa: S101


# -- the real tree -------------------------------------------------------------------------------


def _gatesrc_value(key: str) -> str:
    out = subprocess.run(  # noqa: S603
        ["/bin/bash", "-c", f'. ./.gatesrc >/dev/null 2>&1 </dev/null; printf %s "${{{key}-}}"'],
        cwd=REPO, capture_output=True, text=True, stdin=subprocess.DEVNULL, check=False,
    )  # fmt: skip
    return out.stdout


def test_gatesrc_declares_the_kit_the_changelog_contract_and_the_single_push() -> None:
    assert _gatesrc_value("GOH_SHIP_RELEASE") == "tools/ship_release.sh {version}"  # noqa: S101
    assert _gatesrc_value("GOH_SHIP_CHANGELOG") == "cut"  # noqa: S101
    assert _gatesrc_value("GOH_SHIP_RELEASE_PUSHES") == "1", (  # noqa: S101
        "release.sh installs and then pushes main and the tag once; a push step before it would run the "
        "push gate over a tree whose installed binary is stale (tools/installed_freshness.py)"
    )
    assert _gatesrc_value("GOH_INSTALLS") == "multitop"  # noqa: S101


def test_the_kit_is_executable_and_names_exactly_the_crates_that_follow_the_workspace_version() -> None:
    assert KIT.stat().st_mode & stat.S_IXUSR  # noqa: S101
    text = KIT.read_text()
    named = set(re.search(r'^WORKSPACE_CRATES="([^"]*)"', text, re.MULTILINE).group(1).split())
    follows = set()
    for manifest in (REPO / "crates").glob("*/Cargo.toml"):
        body = manifest.read_text()
        if re.search(r"^version\.workspace\s*=\s*true", body, re.MULTILINE):
            follows.add(re.search(r'^name = "([^"]+)"', body, re.MULTILINE).group(1))
    assert named == follows, f"the kit rewrites {sorted(named)}; the workspace version reaches {sorted(follows)}"  # noqa: S101


def test_the_real_lockfiles_agree_with_the_manifest_for_every_crate_the_kit_rewrites() -> None:
    version = re.search(r'\[workspace\.package\]\nversion = "([^"]+)"', (REPO / "Cargo.toml").read_text())[1]
    for lock in (REPO / "Cargo.lock", REPO / "fuzz" / "Cargo.lock"):
        found = _versions(lock)
        for name in ("multitop", "multitop-agent", "multitop-spawn", "multitop-testassert"):
            if name in found:
                assert found[name] == version, f"{lock.relative_to(REPO)} names {name} {found[name]}, not {version}"  # noqa: S101
