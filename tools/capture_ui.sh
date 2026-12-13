#!/usr/bin/env bash
# The offscreen capture goh's pre-push step runs (.gatesrc GOH_CAPTURE, MON.CAPTUREDECL).
#
#   GOH_CAPTURE_OUT=DIR tools/capture_ui.sh
#
# Never a screen grab: `screencapture` without Screen Recording gives black frames that say
# nothing. Two halves, both offscreen:
#   1. render_views draws every screen through `multitop::ui::draw` into ratatui's TestBackend
#      from fixture state (canned snapshots, a mock credential store: no real host, no secret)
#      and, with MULTITOP_VIEWS_CELLS set, writes each frame's styled cells.
#   2. tools/capture_png.py paints the 120x35 frames as PNGs, over a dark and a light terminal.
set -euo pipefail
src="${BASH_SOURCE[0]}"
case "$src" in */*) ;; *) src="./$src" ;; esac
cd "${src%/*}/.."
here="$PWD"
cd "$OLDPWD"
GOH="${GOH_DIR:-${GOH:-$HOME/.local/share/goh/root}}"
# shellcheck source=/dev/null # goh's tui/lib.sh: outside this repo; gates_of_heck lints it
. "$GOH/tui/lib.sh"
out="${GOH_CAPTURE_OUT:-}"
[ -n "$out" ] || die "GOH_CAPTURE_OUT is unset -- name the directory the PNGs go to"
cells="$(mktemp -d "${TMPDIR:-/tmp}/multitop-capture.XXXXXX")"
trap 'rm -rf "$cells"' EXIT
info "render every screen offscreen (cargo test --test render_views)"
MULTITOP_VIEWS_CELLS="$cells" cargo test --quiet --manifest-path "$here/Cargo.toml" \
    -p multitop --test render_views >/dev/null \
    || die "render_views failed -- run: cargo test -p multitop --test render_views"
bash "$GOH/gates/python.sh" "$here/tools/capture_png.py" "$cells/120x35" "$out"
ok "capture written to $out"
