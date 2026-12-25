#!/bin/bash
# Runs one cargo command at a time across worktrees with one shared cache, so Rune compiles once.
#   tools/build.sh cargo xtask bundle --sign -
set -euo pipefail
common=$(cd "$(git rev-parse --git-common-dir)" && pwd)
export CARGO_TARGET_DIR=${common%/.git}/target
gate=()
command -v ak >/dev/null && gate=(ak host gate --)
exec lockf -k "$CARGO_TARGET_DIR/nitfix-build.lock" "${gate[@]}" "$@"
