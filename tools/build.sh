#!/bin/bash
# Runs one cargo command at a time across worktrees with one shared cache, so Rune compiles once.
# Builds already take turns, so each one runs at normal priority once the host has room.
#   tools/build.sh cargo xtask bundle --sign -
set -euo pipefail
common=$(cd "$(git rev-parse --git-common-dir)" && pwd)
export CARGO_TARGET_DIR=${common%/.git}/target
gate=()
command -v ak >/dev/null && gate=(ak host gate --low-priority=false --)
exec lockf -k "$CARGO_TARGET_DIR/nitfix-build.lock" ${gate[@]+"${gate[@]}"} "$@"
