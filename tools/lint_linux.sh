#!/usr/bin/env bash
# Lint the WHOLE workspace on Linux (glibc, the CI configuration) in a
# container, with the same system libraries CI installs. The musl agent lint
# in .gatesrc covers the crate that ships to Linux; vault and multitop need
# dbus/tss headers to build there at all, so their Linux half -- every
# #[expect] that is fulfilled on one OS only -- was invisible until CI. This
# is that CI job, runnable before the push (Colima or Docker Desktop).
#
#   tools/lint_linux.sh          # clippy --workspace --all-targets --all-features, -D warnings
#
# A PASS IS PROVEN, NEVER INFERRED (MON.LINTLINUX, 2026-11-13). The step once read PASSED while
# its container died of input/output errors on a full disk: the verdict was the container's exit
# status, in a script whose `a && b` lines exempt `a` from errexit, whose tar pipe had no
# pipefail, and whose every line of output went to /dev/null -- so a lost verdict looked like a
# clean one. Now the container prints MONITOR_LINT_LINUX_OK <rustc --version> as its LAST act,
# after clippy succeeded on the pinned compiler, and this script passes only on exit 0 AND that
# line. Anything else is FAILED, with the log's tail.
#
# The toolchain is ONE pin (RUST_VERSION): it names the base image, the built image, and
# RUSTUP_TOOLCHAIN, which overrides rust-toolchain.toml's floating `stable` so the container
# cannot fetch a different compiler at run time (rust:1.99.1 pulled 1.100 on every run). Raise it
# with the host's stable (`rustc --version`), in its own commit.
set -euo pipefail
src="${BASH_SOURCE[0]}"
case "$src" in */*) ;; *) src="./$src" ;; esac
cd "${src%/*}/.."
ROOT="$PWD"
cd "$OLDPWD"
GOH="${GOH_DIR:-$HOME/.local/share/goh/root}"
# shellcheck source=/dev/null # goh's tui/lib.sh: outside this repo; gates_of_heck lints it
. "$GOH/tui/lib.sh"

RUST_VERSION="${MONITOR_LINT_RUST_VERSION:-1.100.0}"
DEBIAN=bookworm
BASE_IMAGE="rust:$RUST_VERSION-$DEBIAN"
IMAGE="monitor-linux-lint:$RUST_VERSION-$DEBIAN"
# Named volumes, not host paths and not the container's writable layer: the cargo target and
# registry live on the VM's own Linux filesystem (the Linux artifacts must not land in the repo's
# target/, and a bind mount through virtiofs lost exec bits for divoom-control, DV.LINTEXEC),
# and they persist across `colima stop`, so the cache stays warm.
TARGET_VOLUME="${MONITOR_LINT_TARGET_VOLUME:-monitor-linux-lint-target}"
CARGO_VOLUME="${MONITOR_LINT_CARGO_VOLUME:-monitor-linux-lint-cargo}"
SENTINEL="MONITOR_LINT_LINUX_OK"
# One log per run: a fixed name was truncated by any second run started meanwhile (another gate,
# the suite under xdist), which wiped this run's sentinel before the grep and failed a clean clippy
# (tests/test_hosted_linux_gate.py). Kept on failure, its path printed; removed when green.
LOG="$(mktemp "${TMPDIR:-/tmp}/monitor_lint_linux.XXXXXX")"

# Start the container runtime when it is down, and stop it after only if goh
# started it and no other gate still holds it (goh lib/container_runtime.sh).
# shellcheck source=/dev/null # goh's lib/container_runtime.sh: outside this repo; gates_of_heck lints it
. "$GOH/lib/container_runtime.sh"
trap goh_container_runtime_down EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
# The container runs the HOST's architecture: arm64 on the owner's Apple-silicon Mac, amd64 on an
# x86_64 Linux runner, which cannot exec an arm64 image (multitop run 42926394892: "exec format
# error"). `ARCH` is the seam (house rule 3); a 32-bit or unknown host is refused, never guessed.
# $HOSTTYPE is bash's own machine name (no `uname` started for it): aarch64 or arm64 on Apple silicon.
case "${ARCH:-$HOSTTYPE}" in
    arm64|aarch64) PLATFORM=linux/arm64 ;;
    x86_64|amd64) PLATFORM=linux/amd64 ;;
    *) err "lint_linux: unsupported host architecture '${ARCH:-$HOSTTYPE}' (64-bit arm64 or x86_64 only)"; exit 2 ;;
esac
goh_container_runtime_up "monitor lint_linux" || { err "lint_linux: FAILED -- no container runtime"; exit 1; }

# fail_with <what>: the one way out on a bad verdict. Shows the log's tail (the container's own
# words), names FAILED, and exits non-zero. `exit`, not `return`: nothing here may fall through.
fail_with() {
    [ -s "$LOG" ] && tail -n 40 "$LOG" >&2
    err "lint_linux: FAILED -- $1 (full log: $LOG)"
    exit 1
}

# The image: the named base plus the system libraries CI installs and the clippy component, built
# ONCE under a tag that carries the toolchain (raising the pin builds a new image). Baked in, so
# a run needs no apt and no rustup network step to start.
: > "$LOG"
if ! "$DOCKER" image inspect "$IMAGE" >/dev/null 2>&1; then
    info "building $IMAGE (one time: $BASE_IMAGE + libdbus-1-dev libtss2-dev pkg-config + clippy)"
    printf 'FROM %s\nRUN set -eux; apt-get update -qq; apt-get install -y -qq libdbus-1-dev libtss2-dev pkg-config; rm -rf /var/lib/apt/lists/*; rustup component add clippy\n' \
        "$BASE_IMAGE" | "$DOCKER" build -t "$IMAGE" - >"$LOG" 2>&1 \
        || fail_with "image build"
fi

# THE COMMIT, NOT THE TREE (MON.LINTLINUXTREE). The container used to tar the live checkout through
# a read-only bind mount, so a land whose checkout was edited meanwhile failed with `tar: .: file
# changed as we read it` (land run 01797155294950201000), and the lint judged whatever the tree held
# then -- files no commit has. The sha is read once, here, and `git archive` of it is the whole
# input: no history, no host build cache and no untracked .cargo/config.toml (its sccache wrapper
# and shared target dir point at paths the container lacks) can reach it, because none is in a
# commit. MONITOR_LINT_REV names another revision; HEAD is the commit a push or a land is judging.
SHA="$(git -C "$ROOT" rev-parse --verify "${MONITOR_LINT_REV:-HEAD}^{commit}")" \
    || { err "lint_linux: FAILED -- no commit to lint (${MONITOR_LINT_REV:-HEAD} in $ROOT)"; exit 1; }
info "clippy on $PLATFORM ($IMAGE, rustc $RUST_VERSION) over ${SHA:0:12}"
set +e
git -C "$ROOT" archive --format=tar "$SHA" | "$DOCKER" run -i --rm --platform "$PLATFORM" \
  -v "$TARGET_VOLUME":/cache/target -v "$CARGO_VOLUME":/cache/cargo \
  -e CARGO_TARGET_DIR=/cache/target -e CARGO_HOME=/cache/cargo -e RUSTC_WRAPPER= \
  -e RUSTUP_TOOLCHAIN="$RUST_VERSION" -e WANT_RUST="$RUST_VERSION" -e SENTINEL="$SENTINEL" \
  -e PATH="/usr/local/cargo/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin" \
  -w /tmp "$IMAGE" bash -c '
    # pipefail and nounset are what the old `a && b` lines and the bare tar pipe lacked: every
    # failure here stops the script, and the SENTINEL below is reachable only past all of them.
    set -euo pipefail
    # The commit arrives on stdin as a tar (git archive). It once came from a `cp -r` of a bind
    # mount, which failed on a git fsmonitor socket and then ran cargo in /tmp with a message that
    # named neither; then from a tar of that mount, which read a tree that moved under it.
    mkdir -p /tmp/src
    tar -C /tmp/src -xf -
    cd /tmp/src
    test -f Cargo.toml || { echo "the copy produced no Cargo.toml" >&2; exit 1; }
    ver="$(rustc --version)"
    case "$ver" in
      "rustc $WANT_RUST "*) ;;
      *) echo "toolchain drift: the image runs \"$ver\", the pin is $WANT_RUST" >&2; exit 1 ;;
    esac
    cargo clippy --workspace --all-targets --all-features -- -D warnings
    echo "$SENTINEL $ver"' >"$LOG" 2>&1
status=("${PIPESTATUS[@]}")
set -e
rc="${status[1]}"
# A signal's exit (130 INT, 143 TERM) is the caller stopping the step, not a lint verdict: pass it
# on as the trap would, whichever of the status and the trap bash happens to act on first.
case "$rc" in 130|143) exit "$rc" ;; esac
[ "$rc" -eq 0 ] || fail_with "the container exited $rc"
# After the container's verdict, so a container that died first shows its own reason. A reader that
# stopped once it had a whole archive (tar refuses a truncated one, and the sentinel needs its
# Cargo.toml) ends git archive with SIGPIPE (141): that is not a failure; any other status is.
case "${status[0]}" in 0|141) ;; *) fail_with "git archive of $SHA exited ${status[0]}" ;; esac
# Exit 0 is not proof: the verdict is the sentinel, on the pinned compiler.
got="$(grep -m 1 "^$SENTINEL " "$LOG" || true)"
[ -n "$got" ] || fail_with "the container exited 0 but never reported clippy clean (no $SENTINEL line)"
case "$got" in
    "$SENTINEL rustc $RUST_VERSION "*) ;;
    *) fail_with "clippy ran on '${got#"$SENTINEL "}', not the pinned rustc $RUST_VERSION" ;;
esac
ok "linux clippy clean (${got#"$SENTINEL "})"
rm -f "$LOG"
