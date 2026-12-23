#!/usr/bin/env bash
# The fuzz targets still compile against what they fuzz. Two layers, each an argument, both with
# none (tools/fuzz_check.sh [check|build]). The push gate runs them as two steps (.gatesrc,
# MON.FUZZBUILDSCOPE): `check` on every push, `build` when a manifest, the lock, the toolchain or
# fuzz/ changed, and at a release.
#   1. check: `cargo check` over fuzz/Cargo.toml -- cheap, stable toolchain.
#      This is what catches the failure that actually happens: the protocol
#      gained a variant and nobody rebuilt the protocol fuzzer.
#   2. build: `cargo +nightly fuzz build` -- the full ASan build and link. Without
#      cargo-fuzz on nightly, a run of both layers says it skipped this one; `build`
#      alone fails, for a step that did nothing must never be recorded as passed
#      (NOT APPLICABLE, 78, on a hosted runner: ci.yml's fuzz job builds there).
#      Named ON PURPOSE: nightly stays out of `rustup default`
#      (it ICEs on multitop-vault under clippy), and `-Zsanitizer=address` is
#      nightly-only. Do not "simplify" to `cargo fuzz -s none` on stable: it
#      builds, and it turns the vault fuzzers into panic-catchers -- the
#      memory errors ASan exists for go undetected while the gate looks green.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
GOH="${GOH_DIR:-${GOH:-$HOME/.local/share/goh/root}}"
# shellcheck source=/dev/null # goh's tui/lib.sh: outside this repo; gates_of_heck lints it
. "$GOH/tui/lib.sh"
[ $# -le 1 ] || die "usage: tools/fuzz_check.sh [check|build] (got $# arguments)"
layer="${1:-}" # empty: both
case "$layer" in "" | check | build) ;; *) die "unknown layer '$layer' -- usage: tools/fuzz_check.sh [check|build]" ;; esac
targets=(fuzz/fuzz_targets/*.rs)
[ -e "${targets[0]}" ] || die "no fuzz targets found -- fuzz/fuzz_targets is empty"
if [ "$layer" != build ]; then
    # --locked: fuzz/Cargo.lock tracks the workspace's version and dependencies,
    # and an unlocked check silently rewrote it DURING the commit hook -- the
    # commit went through and left the lockfile dirty behind it (the 0.47.3
    # bump). A stale lockfile is a finding with a named fix, not a side effect.
    info "fuzz targets compile (cargo check --locked)"
    cargo check --manifest-path fuzz/Cargo.toml --all-targets --locked --quiet \
        || die "a fuzz target does not compile (cargo names it above), or fuzz/Cargo.lock is stale -- then run: cargo check --manifest-path fuzz/Cargo.toml --all-targets && git add fuzz/Cargo.lock"
    ok "fuzz targets compile"
fi
[ "$layer" != check ] || exit 0
if ! cargo +nightly fuzz --version >/dev/null 2>&1; then
    missing="cargo-fuzz on nightly is not installed (cargo install cargo-fuzz; rustup toolchain install nightly)"
    if [ "$layer" = build ]; then
        [ "${GITHUB_ACTIONS:-}" = true ] || die "$missing -- the ASan build did not run"
        warn "NOT APPLICABLE on this hosted runner: $missing -- not a pass and not a failure"
        exit 78
    fi
    warn "$missing -- the ASan build is SKIPPED"
    exit 0
fi
# The toolchain is a DATED nightly named in fuzz/nightly-pin (why, the upstream
# issue, and how it retires itself are written there). Named at the call site,
# never the default. A machine with nightly but not the pinned one gets the
# install command, not a silent skip: that would be the ASan build gone quiet.
nightly=""
while IFS= read -r line; do
    case "$line" in '#'* | '') continue ;; esac
    nightly="$line"
    break
done < fuzz/nightly-pin
[ -n "$nightly" ] || die "fuzz/nightly-pin names no toolchain"
cargo +"$nightly" fuzz --version >/dev/null 2>&1 \
    || die "the pinned fuzz nightly is not installed -- run: rustup toolchain install $nightly --profile minimal"
# ONE cargo run builds every target (no target named = all of them), so the bins compile and
# link in parallel. One run per target was seven cargo runs in a row, 175-467 s of the push gate
# (CIP.MONITOR.REGRESS). Only a red build pays for a run per target, to name the one that broke
# (tests/test_fuzz_check.py holds both halves).
info "cargo +$nightly fuzz build (all ${#targets[@]} targets in one run)"
if ! cargo +"$nightly" fuzz build >/dev/null 2>&1; then
    for t in "${targets[@]}"; do
        name="${t##*/}"
        name="${name%.rs}"
        info "cargo +$nightly fuzz build $name"
        cargo +"$nightly" fuzz build "$name" >/dev/null 2>&1 || die "fuzz target $name does not build under ASan ($nightly)"
    done
    die "the fuzz targets do not build together under ASan ($nightly), though each builds alone"
fi
ok "fuzz targets build under AddressSanitizer"
