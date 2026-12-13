#!/usr/bin/env bash
# Coverage gate for the workspace — delegating shim.
#
# The gate itself lives in gates_of_heck (gates/coverage_gate.sh --lang rust),
# which every caller here already reaches through this one path: the commit
# gate (tools/commit_gates.sh), GOH_CI_STEPS in .gatesrc, and CI. One definition of the
# floor and its exclusions; none of them can drift weaker than another.
#
# 95% floor on LINE coverage, ignoring files that are inherently untestable in
# CI: they take over the real terminal, talk to the OS credential store or the
# Secure Enclave, spawn real SSH children, or run at build time rather than
# under the suite. Those exclusions are structural — each one is named in the
# regex below with its reason so the list cannot quietly grow.
#
# The rule for adding one: the file must be untestable *by construction*, not
# merely untested. If a seam would make it testable, add the seam instead.
#
# Ignored and why. Each entry is the one file its alternative in --ignore hides: the regex is
# anchored `(^|/)(path|path...)$`, because llvm-cov searches it in every source path and a bare
# basename hid more than its reason named (MON.COVEXCLUDESTALE, 2026-12-01: `spawn\.rs` hid four
# files, `sys\.rs` two, `enclave\.rs` two, `main\.rs` agent's beside multitop's, `sparkline\.rs`
# none). tests/test_coverage_excludes.py holds the two lists equal and each entry to one file.
#   crates/multitop/src/password_store.rs -- OS keychain; the mock covers the logic,
#                       the OS path is CI-only and a real read puts a dialog on screen
#   crates/multitop/src/ssh/spawn.rs -- spawns the real SSH/agent child processes
#   crates/multitop/src/mcp/spawn.rs -- starts a host's `mcp_host` over ssh or `sh -c`;
#                       everything a session says is client.rs, tested over a pipe
#   crates/multitop/src/main.rs -- entry point, exercised by the binary not the suite
#   crates/multitop/src/run/entry.rs -- the same, one level down: `run()`
#                       calls `ratatui::init` and reads the process's own stdin,
#                       so a test running it fights the developer for the
#                       terminal it is printing into. Everything decidable
#                       without a terminal lives in `run/`'s other modules and
#                       is tested there.
#   crates/multitop/build.rs -- build script; cargo runs it while compiling, never
#                       from a test binary
#   crates/multitop/src/tasks/kill.rs -- kill/renice/tail through a real SSH exec
#                       child (exec_runner.rs)
#   crates/multitop/src/tasks/exec_runner.rs -- connects to a remote SSH pty and
#                       uploads the agent, needs a live remote host
#   crates/agent/src/sys.rs -- the non-Linux sampler: mach host and libproc calls
#                       through libc (the /proc parser is proc_sys.rs, which is
#                       judged like any other file)
#   crates/vault/src/secure_enclave.rs -- macOS Security framework
#   crates/vault/src/keychain.rs -- the OS credential store under the rollback anchor and
#                       the rate limiter's count; a real read or write puts a dialog on
#                       screen. What either record decides is tested over MemoryAnchor
#   crates/vault/src/fprintd.rs -- Linux fingerprint daemon over D-Bus
#   crates/vault/src/tpm2.rs -- sealing the vault key to a TPM. Needs TPM
#                       hardware and `tss` group access to /dev/tpmrm0, so CI
#                       can execute none of it. The round trip is an
#                       `#[ignore]`d test run by hand on a machine that has one
#                       -- visibly not run, rather than a gate reporting success
#                       for doing nothing. The framing around the sealed blob is
#                       pure and IS tested.
#   crates/vault/src/api/enclave.rs -- unlocking by touch and repairing the
#                       enclave wrapper. Needs Secure Enclave hardware holding a
#                       key bound to this machine's enrolled biometric set, so
#                       no test can execute it. Split out of `unlock.rs` for
#                       this reason: mixed in, it hid which of the *password*
#                       paths were genuinely untested. The decision it feeds --
#                       `Vault::biometric_available`, which picks the door the
#                       user is shown -- stays in `unlock.rs` and is tested.

set -euo pipefail

if top="$(git rev-parse --show-toplevel 2>/dev/null)"; then cd "$top"; fi

# The gate's environment, whoever runs this: goh's runner sources .gatesrc before every step,
# and .gatesrc exports MULTITOP_MOCK_KEYCHAIN, which decides whether a spawned multitop reaches
# history_store past its mock guard. A bare run without it covered 20 more multitop lines than
# the gate did on the same tree, and that bare reading became a floor the push then failed
# (MON.COVMEASURED, 2026-12-01: 11525 bare against 11505 gated, of 12818).
# shellcheck source=/dev/null
. ./.gatesrc >/dev/null 2>&1 </dev/null

GOH="${GOH_DIR:-$HOME/.local/share/goh/root}"

# The uniform floor stays 95; tools/coverage_floors.json lowers ONE crate at a time to its honest
# measured value (GOH.CRATEFLOOR) after goh v0.137.1 stopped forgiving spans (GOH.SPANFORGIVE,
# owner ruling 2026-11-18). Queue item COVUP.MONITOR raised multitop, the last, back to 95
# (95.09, 2026-12-02), so the file lowers none.
FLOOR=95
FLOORS_JSON="${MONITOR_COV_FLOORS:-tools/coverage_floors.json}"
# The per-crate counts goh's merge writes (lcov_merge --summary), removed first so a run that wrote
# none is a red gate, never a judgment of the last run's tree. MONITOR_COV_SUMMARY and
# MONITOR_COV_FLOORS stand in for the two paths in tests/test_coverage_per_crate.py.
SUMMARY="${MONITOR_COV_SUMMARY:-target/llvm-cov/lcov-parts/summary.json}"
rm -f "$SUMMARY"
# target/lcov.info is the per-line record the NEXT reader (diff coverage, a lane's per-line diff)
# takes as this run's. A run that exits red before the write at the foot left the previous run's
# file in place, read as current (MON.STALELCOV, 2026-12-02). It goes first, so a red run leaves
# none; a green run writes it and stamps it with the commit it measured (lcov.info.commit).
# MONITOR_COV_LCOV and MONITOR_COV_PARTS stand in for the two paths in tests/test_coverage_per_crate.py.
LCOV="${MONITOR_COV_LCOV:-target/lcov.info}"
PARTS_DIR="${MONITOR_COV_PARTS:-target/llvm-cov/lcov-parts}"
rm -f "$LCOV" "$LCOV.commit"
"$GOH/gates/coverage_gate.sh" --lang rust --floor "$FLOOR" --floors-json "$FLOORS_JSON" \
    --ignore '(^|/)(crates/multitop/src/password_store\.rs|crates/multitop/src/ssh/spawn\.rs|crates/multitop/src/mcp/spawn\.rs|crates/multitop/src/main\.rs|crates/multitop/src/run/entry\.rs|crates/multitop/build\.rs|crates/multitop/src/tasks/kill\.rs|crates/multitop/src/tasks/exec_runner\.rs|crates/agent/src/sys\.rs|crates/vault/src/secure_enclave\.rs|crates/vault/src/keychain\.rs|crates/vault/src/fprintd\.rs|crates/vault/src/tpm2\.rs|crates/vault/src/api/enclave\.rs)$'

# goh judges the TOTAL against the floor, and a crate alone only when the floors file lowers it, so
# a crate could slide under 95 inside a passing total unseen (MON.COVPERCRATE: agent read 94.99%
# beside a 95.09% total at 20de3fa). Each crate is judged here against the same floor.
python3 tools/coverage_per_crate.py --floor "$FLOOR" --floors-json "$FLOORS_JSON" --summary "$SUMMARY"

# CI uploads target/lcov.info as a workflow artifact (if-no-files-found:
# error). The central gate writes per-target exports under
# target/llvm-cov/lcov-parts/; concatenate them so that contract keeps
# holding without re-running anything.
parts=("$PARTS_DIR"/part-*.info)
if [ -e "${parts[0]}" ]; then
    case "$LCOV" in */*) mkdir -p "${LCOV%/*}" ;; esac
    : >"$LCOV"
    for p in "${parts[@]}"; do
        cat "$p" >>"$LCOV"
    done
    git rev-parse HEAD >"$LCOV.commit"
fi
