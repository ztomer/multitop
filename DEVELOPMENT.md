# Development Guide

Internal documentation for contributors and maintainers.

## Quick Links

| Topic | Document |
|-------|----------|
| **Release Process** | [RELEASE.md](RELEASE.md) |
| **Roadmap** | [docs/roadmap.md](docs/roadmap.md) — the single forward-looking backlog |

## Optional: faster local builds

`sccache` caches compiled crates and cuts rebuild times noticeably on this
workspace. To use it:

```bash
brew install sccache          # or: cargo install sccache
mkdir -p .cargo
printf '[build]\nrustc-wrapper = "sccache"\n' > .cargo/config.toml
```

`.cargo/config.toml` is gitignored on purpose. It was committed once, and
because a `rustc-wrapper` must exist on every machine that builds the project,
CI died before compiling anything:

```
error: could not execute process `sccache .../rustc -vV` (never executed)
Caused by: No such file or directory (os error 2)
```

A build wrapper is a property of the machine, not of the project.

## Release Workflow

See [RELEASE.md](RELEASE.md) for details. Cutting a release is one command —
it bumps the version, refreshes `Cargo.lock`, commits, tags, pushes, publishes
the GitHub release, and updates the Homebrew tap:

```bash
./release.sh v0.49.1
```

Do not run the steps by hand: that is how `v0.21.0` and `v0.22.0` ended up
tagged but never released, with Homebrew left on `v0.20.10`.

## Commit Gates

Every gate below runs on **every commit** -- the stock `.githooks/pre-commit`
hands off to `tools/gate.sh --staged`, which runs the house structural gate and
then this repo's list in `tools/commit_gates.sh` -- and again in CI (`.github/workflows/ci.yml`) where it cannot be bypassed. The two lists are
deliberately identical: a local gate weaker than CI is a gate that lets you push
red, which is how ten deprecations once shipped green.

| Gate | Command | What it stops |
|------|---------|---------------|
| Gate parity | `python3 tools/check_gate_parity.py` | A gate named in one of the three lists and not the others |
| No emoji | `structural.sh` (gates_of_heck) | Decorative emoji anywhere, including as unicode escapes. Lived at `tools/check_no_emoji.py` until the shared house gates took it |
| Test-only code | `python3 tools/check_test_only_code.py` | A function exercised only by tests, whose live duplicate is then untested |
| Key hints | `python3 tools/check_key_hints.py` | A user-facing string naming a key nothing binds |
| Keychain isolation | `python3 tools/check_keychain_isolation.py` | A test reaching the real OS keychain and stopping the suite on a dialog |
| Row 0 owner | `python3 tools/check_row0_owner.py` | A pane's view assigned outside `panel.rs`, which overwrites the banner |
| Magic numbers | `python3 tools/check_magic_numbers.py` | A literal carrying meaning nobody wrote down |
| Agent version | `python3 tools/check_agent_version.py` | Workspace `0.44.x` not inside `x86_64/aarch64` agent → stale `Hello` loop |
| Codesign | `python3 tools/check_codesign.py` | Ad-hoc `Identifier=multitop-abc123` → keychain “Always Allow” per-build |
| Formatting | `cargo fmt --all -- --check` | |
| Clippy | `cargo clippy --workspace --all-targets --all-features -- -D warnings` | |
| End-to-end suites | `python3 -m pytest tests/` | A defect only the running binary shows -- the exec channel against live hosts, and the app itself in a real terminal |
| Line-count ratchet | `python3 tools/ratchet_check.py` | A production file growing past its recorded ceiling |
| Fuzz targets compile | `cargo check --manifest-path fuzz/Cargo.toml --all-targets` | A fuzz target that stopped compiling because what it fuzzes changed shape |
| Coverage | `bash tools/coverage_check.sh` | Line coverage below 95%, in the workspace or in any one crate |

The three places gates are named -- `tools/commit_gates.sh`, `ci.yml` and `GOH_CI_STEPS` in
`.gatesrc` (what the pre-push hook runs, through `tools/checkers.sh`, which
globs `tools/check_*.py`) -- are compared against each other by the first gate,
and against what is actually in `tools/`. They had drifted before: this file
itself said "three gates" while CI ran six and the old `local-ci.py` ran two.
A comment asking people to keep lists in step is not a gate; that one is.

Each checker has a `--self-test` that proves it still *detects* before it is
trusted to report clean, and the hook runs it first. A checker that has quietly
stopped detecting reports a clean tree exactly like a clean tree does -- the
emoji gate missed escaped codepoints entirely until a padlock turned up in a
repo it called clean.

To run the whole set before pushing:

```bash
tools/gate.sh --full
```

The pre-push hook runs exactly that, once: the ONE step list in `.gatesrc`
(`GOH_CI_STEPS`) through `gates_of_heck/gates/local_ci.sh` -- structural gates,
every checker with its self-test, the house Rust gate (including the musl agent
configuration), `cargo audit`, the tests, the python suites, the ratchet, the
fuzz targets (`tools/fuzz_check.sh check` always; `tools/fuzz_check.sh build`,
the ASan build, which needs nightly cargo-fuzz), the benchmark thresholds (`tools/bench_check.py`), the 95% coverage
floor, and the whole workspace's clippy on Linux in a container
(`tools/lint_linux.sh`, needs Colima or Docker running). Until 2026-09-14 this
was `scripts/local-ci.py`, a 481-line orchestrator with its own copy of the
checker list -- the third list the gate-parity checker existed to police.

A step with a `[scope=...]` prefix runs on a push only when one of the paths it
names changed; otherwise the gate prints `NOT RUN, not passed` for it. A
release, any push with a tag, a new branch, and `tools/gate.sh --full` by hand
run every step.

The hooks are gates_of_heck's stock delegates (`install.sh` owns them and
overwrites them on a reinstall), so nothing repo-specific lives in
`.githooks/`. The pre-push one runs the gate on the **pushed commit in a clean
worktree** (gates_of_heck's push gate), never on the working tree.

**Pushing a tag skips it** when the remote already has the commit it names and
that commit's own push ran every step: re-running the suite against it cannot
learn anything. If that push left a scoped step out, the tag's push runs them
all. Cutting v0.43.0 ran the full suite four times before this changed, and the
tag run is the one a timeout killed halfway through the release. The tag's
version claim is still checked against its commit.

The **benchmark thresholds** and the installed binary's freshness
(`tools/installed_freshness.py`) are judged at a release, whose push carries the
tag; a plain push runs them only when the check or the bench itself changed. The
ratchet and the fuzz targets run in all three places, each moved there after it
caught something too late: the ratchet went red on a commit the hook passed, and
a fuzz target stopped compiling and reached a release.

### When a push looks stuck

A branch push runs the pre-push hook first, which is the whole suite -- expect
~15 silent minutes, not a hang. Two evenings have now been spent debugging
pushes that were working, and killing them mid-hook orphaned full suites that
then contended the next attempt. Before killing anything:

1. `ps` the chain: `git push` waits in `wait_or_whine` on the hook, and the
   hook's children (`cargo test`, `pytest`, `llvm-cov`) are the progress.
   A `git-remote-https` parked in `CLOSE_WAIT` is idle, not stuck -- sample
   the *parent* (`sample <pid> 8`), which names the actual wait.
2. Gate runs serialize per clone (`tools/gate_lock.py`, heartbeat while
   waiting, `GATE_LOCK=0` escapes). A second suite alongside -- a killed
   push's orphaned hook, a commit during a push -- queues instead of
   contending, which is what the timing flakes feed on.
3. Never read `$?` after a pipe: `git push … | head; echo $?` reports `head`,
   not git. `set -o pipefail`, or capture the rc before piping.
4. A red gate that passes alone gets one calm retry before anyone debugs it:
   this box is shared, and export/timeout flakes under parallel load have
   now outnumbered real regressions three to zero.
5. `git push --dry-run` proves nothing about authentication: ref discovery
   on a public repo is anonymous, so it succeeds while the real POST would
   fail. `tools/push_probe.sh` checks the stages that matter --
   reachability, authed discovery, push permission -- each timed, each
   named, in seconds. Run it before theorizing about the transport.
6. Backgrounded gate runs stay observable: `local_ci.sh` prints one line per
   step as it starts and finishes, so `tail -f` the log instead of wondering
   whether it stalled.

### The toolchain is pinned; only `cargo fuzz` steps outside it

`rust-toolchain.toml` pins the workspace to stable, so the local gate and CI
compile the same code with the same compiler.

This section used to say the opposite -- "There is no `rust-toolchain.toml`, on
purpose", with the reason that a pin would break the fuzz gate. Both halves were
wrong: the file exists, and `cargo fuzz` is invoked as `cargo +nightly fuzz`,
which overrides a pin rather than being blocked by one. A doc that states a
constraint the code does not have is the same defect as a comment that does; it
is only harder to notice.

Nightly is still reachable, and the two can run different lint sets. The gate
runs on the pinned stable toolchain, which is what CI uses. The tree carries no
`#[allow]` at all (the house Rust gate forbids it): a lint that must be
suppressed gets `#[expect]`, which errors the day it stops firing, and a lint
that fires on one platform only gets `#[cfg_attr(<that cfg>, expect(...))]` --
`tools/lint_linux.sh` and the musl agent config in `.gatesrc` are how the
other platform's half is linted from this machine.

### Hello + agent embedding

Every stream starts with `Hello` (`agent_version` + `proto_version`/`min`) — see `crates/agent/src/proto/mod.rs` — `Hello` at :86, `is_valid` :105, `is_compatible` :135, `needs_replacement` :159. The client validates `is_valid`/`is_compatible`, rejects duplicate Hello, and never downgrades a newer remote. `build.rs` panics for `release` when `CARGO_PKG_VERSION` not inside the musl binary (stale `0.44.0` inside `0.44.1` looped forever); `tools/check_agent_version.py` gates the same in the hook, CI and the pre-push list. Always build the release with `./build.sh` — `cargo build -p multitop` alone embeds `missing` or stale.

`build.sh` also `codesign --identifier com.ztomer.multitop` for `TARGET/*multitop` + `~/.cargo/bin/multitop`; `tools/check_codesign.py` (auto-fixes) keeps `Always Allow` in `login.keychain` from expiring on each ad-hoc build (`multitop-abc123`).

### Vault as source of truth

`vault.bin` is the source of truth to *report*, but a run that needs a password and finds `None` in the vault must fall back to `login.keychain` (`crates/multitop/src/vault.rs:71`). New vaults are seeded from `panel.sudo_password` *or* `password_store::load` (`crates/multitop/src/app/vault.rs:219`), and `VaultUnlocked` `crates/multitop/src/app/apply.rs:344` reloads `vault.hosts()` into `panels` so the upgrade view shows `Stored` not `will prompt`. Without this, `0.33:22`/`0.90:22` stayed `Unset` even though the vault held `mangarkongar`.

### The TPM round trip

Sealing needs real TPM hardware and access to `/dev/tpmrm0`, which is
`tss`-group only, so the round-trip test is `#[ignore]`d rather than skipped
silently -- a test that passes for doing nothing is worse than one that is
visibly not run. On a Linux machine with a TPM:

```bash
cargo test -q -p multitop-vault --lib --no-run   # note the binary it prints
sudo <that binary> tpm2 --ignored --nocapture
```

`sudo cargo` does not work: rustup's shims are not on root's PATH.

What it protects is **machine binding** -- a vault file copied elsewhere cannot
be unsealed -- and not the fingerprint. A TPM cannot check one; `fprintd` is a
userspace yes/no. See the module docs in `crates/vault/src/tpm2.rs`.

### Checking the Linux-only code from a Mac

`fprintd.rs`, the `secure_enclave` stubs and the Linux arms of `api/` are
`cfg`-gated away on macOS, so nothing local compiles them and they can rot
silently -- they had, for long enough to drift a whole zbus major version, while
CI was failing earlier for an unrelated reason and never reached them.

CI builds them now, and that is the real gate. To check before pushing, without
waiting for a CI round trip: `cargo check` does not link, so stub `.pc` files are
enough to satisfy the `tss-esapi-sys` build script.

```bash
rustup target add x86_64-unknown-linux-gnu
mkdir -p /tmp/pc
for lib in tss2-sys tss2-esys tss2-tctildr tss2-mu; do
  printf 'Name: %s\nDescription: stub\nVersion: 4.1.3\nLibs:\nCflags:\n' "$lib" > "/tmp/pc/$lib.pc"
done
PKG_CONFIG_ALLOW_CROSS=1 PKG_CONFIG_PATH=/tmp/pc \
  cargo clippy -p multitop-vault --all-targets --all-features \
  --target x86_64-unknown-linux-gnu -- -D warnings
```

The whole workspace will not cross-compile this way -- some C dependencies need
a Linux toolchain -- but the vault crate is where all the platform-gated code
is, and it does.

Enable the hooks after cloning (a one-time, per-clone setting -- it sets
`core.hooksPath`, and records the stock hooks it installed):

```bash
"${GOH_DIR:-$HOME/.local/share/goh/root}/install.sh"
```

Clippy runs with `--all-targets` on purpose: tests and benches inherit the
workspace lint config, and that is exactly where warnings have accumulated.
Fix warnings properly — do not silence them with `#[allow]`.

### Keychain isolation

An integration test binary is compiled without `cfg(test)`, so
`password_store::is_mock_enabled()` is false unless the test says otherwise, and
anything reaching `password_store` -- including `passwords::open`, via
`Panel::ensure_sudo_password` -- then queries the **real** OS keychain. Every
rebuild changes the binary's code signature, so macOS raises a keychain-access
dialog and the suite stops dead waiting for someone to type their login
password. A test can also overwrite or delete credentials the user depends on.

Divert the store first, and hold the guard for the whole test body:

```rust
let _guard = password_store::lock_for_test();   // lock_for_test_async().await in #[tokio::test]
password_store::enable_mock_store();
password_store::clear_mock_store();
```

Only the Susan Kare icon set is permitted in place of emoji:
`→ · ✓ ✗ ⚠ ↔ ↑ ↓`, plus the Mac key glyphs `← ⌘ ⌥ ⌨`.

## Tests

Three shapes, and the distinction matters:

| Shape | Where | What it proves |
|-------|-------|----------------|
| Unit | `#[cfg(test)]` in `src/` | One function's contract. Compiled with `cfg(test)`, so the credential store is mocked automatically. |
| Integration | `crates/*/tests/` | A path through the real API. Compiled **without** `cfg(test)` — see Keychain isolation below. |
| Keystroke-through-render | `config_panel_e2e.rs`, `filter_e2e.rs` | Real `KeyEvent`s through `run::handle_key`, then a real `ui::draw` into a `TestBackend`. |

That third shape exists because the suite once had thorough coverage of
`handle_key` and `password_actions::apply` and never once ran the renderer, so a
panic in `config_ui::draw` was invisible to all of it. Anything that changes the
Configuration panel or the grid belongs there.

Both of those files end in a sweep that walks every key sequence the panel
accepts to a fixed depth and draws each frame. The class being ruled out is "a
state the UI can reach that the renderer cannot draw" — one reported crash is an
instance of it, and only walking the reachable states covers the class.

## Test Commands

```bash
# Everything
cargo test --workspace --all-features

# A single suite: each crate's integration tests are modules of one binary, tests/it
cargo test -p multitop --test it server_settings_test::
```

A new integration test is a module of its crate's `tests/it` (`crates/multitop/tests/it/main.rs`), never a new
`tests/*.rs` (each of those is a binary cargo links and starts on its own).
Only a test that changes the process every module shares -- `set_var`, a
signal to its own pid, a global allocator, a re-run of its own binary -- is a
file of its own, listed with its reason in `tests/test_rust_test_binaries.py`,
which fails on anything else (MON.SPAWNTESTBINS).

`--test-threads=1` is no longer required. Tests that touch the process-global
mock credential store take a guard (`password_store::lock_for_test`, or
`lock_for_test_async` inside `#[tokio::test]`) for the duration of the test
body, so they serialize against each other without serializing the whole suite.
Hold the guard for the entire test — dropping it early re-opens the race.

## Live SSH Tests

The SSH-backed tests are `#[ignore]`d because they need a real reachable host.
CI never runs them; run them by hand against real machines.

> **Never point a live test at a real upgrade command.** Use a read-only
> stand-in — `ls -l ; ls -l` — so the tests exercise the full SSH, streaming,
> locking, and exit-code paths without touching packages on the target. The
> tests in `upgrade_loop_remote_e2e.rs` already hard-code safe commands
> (`ls -l`, `true`, `echo`, `seq`) and never read your `config.toml`, so they
> cannot pick up the real `upgrade_cmd` by accident. Keep it that way: if you
> add a live test, give it a read-only command.

```bash
# Point at a host from your ~/.config/multitop/config.toml
MULTITOP_TEST_SSH_HOST=<host> \
MULTITOP_TEST_SSH_USER=<user> \
MULTITOP_TEST_SSH_PORT=22 \
  cargo test -p multitop --test upgrade_loop_remote_e2e -- --ignored --test-threads=1
```

The host is required, and a loopback name (`localhost`, `127.0.0.1`) is
refused: multitop treats those as this machine and runs the agent locally,
without ssh, so the suite would pass without testing anything it is for. To
test ssh against this Mac, turn on Remote Login and add an alias
(`Host multitop-loop` / `HostName 127.0.0.1` in `~/.ssh/config`), then set
`MULTITOP_TEST_SSH_HOST=multitop-loop`. `test_remote_upgrade_runs_over_ssh`
checks every run really crossed ssh. `upgrade_view_live_e2e` takes the same
variables.

`--test-threads=1` *is* needed here: the tests contend on a per-host remote
lock file, and running them concurrently makes them flap between "ran" and
"lock prevented execution".

`make test-all` runs every live suite: `make test-live` (`./build.sh`, then the
Python live suites, `tests/test_*_live.py`, with `MULTITOP_LIVE=1`) and
`make test-ignored` (the Rust `#[ignore]` ones, so it needs the
`MULTITOP_TEST_SSH_*` variables above); `make -k test-all` runs both even when
the first fails.
`tests/test_exec_live.py` uploads the cross-built agents to the hosts in
`MULTITOP_LIVE_HOSTS` (`user@host:arch`, comma-separated). It has no default, as
the repo names nobody's network: no host, a missing agent or an unreachable host
is an error, never a skip. The Ops view's live tests take theirs from the
`MULTITOP_LIVE_*` variables at the head of `ops_live_test.rs`. A bare `pytest tests/` (the hook,
the push gate, CI) does not collect those files at all (`tests/conftest.py`).

```bash
MULTITOP_TEST_SSH_HOST=<host> MULTITOP_TEST_SSH_USER=<user> make test-all
```

The live telemetry benchmark needs the Linux agent embedded in the binary, so
run `./build.sh` first or it fails with "No x86_64 agent was built into this
binary":

```bash
./build.sh
BENCH_DURATION_SECS=60 BENCH_REMOTE_HOST=<host> BENCH_REMOTE_USER=<user> \
  cargo bench --bench remote_ssh_bench
```

## Build

```bash
# Local build with embedded agents
./build.sh

# Build and install to Homebrew's bindir ($(brew --prefix)/bin)
./install.sh

# Cross-compile with zigbuild (used in CI/Homebrew)
./build.sh --backend zigbuild
```

## Key Files

| File | Purpose |
|------|---------|
| `release.sh` | The release: gates, bump, tag, GitHub release + agent assets, Homebrew formula, `brew fetch` proof |
| `build.sh` | Build script with agent embedding |
| `scripts/convert_logos.py` | Rasterise `logos.bin.zst` patterns to PNGs, for editing |
| `scripts/repack_logos.py` | Repack edited logos back into `crates/multitop/data/logos.bin.zst` |
| `install.sh` | Install built binary to `$(brew --prefix)/bin` |
| `tools/gate_lock.py` | Single-flight lock for gate runs (hooks + `gate.sh --full`) |
| `tools/push_probe.sh` | Staged push path diagnostic (reachability, auth, permissions) |
| `tools/light_terminal_check.py` | Runs the built binary on a light and a dark background and measures every glyph it actually drew against its own cell's background; fails terminal-decided (16/256-colour) escapes |
| `tools/check_no_hard_coded_colour.py` | Fails a 24-bit colour literal in either render crate — it would bypass the palette's adaptation |
| `multitop --print-background` | Which background the terminal reported, and from which probe |
| `Cargo.toml` | Workspace version + dependencies |
| `crates/multitop/Cargo.toml` | Package metadata |
| `config.example.toml` | Sample configuration |
