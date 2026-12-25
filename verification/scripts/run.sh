#!/bin/bash
# Host side of the Python verification scripts.
#   run.sh bundle                           bundle this checkout and remember its commit
#   run.sh <lane> <area/script.py> [slug…]  lease the lane, run the script, write evidence for what passed
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
RUNS=$ROOT/verification/runs
APP=(crates apple catalog xtask assets Cargo.lock Cargo.toml)
cd "$ROOT"
mkdir -p "$RUNS" verification/evidence

if [ "${1:-}" = bundle ]; then
  [ -z "$(git status --porcelain -- "${APP[@]}")" ] || { echo "commit the app changes first" >&2; exit 1; }
  tools/build.sh cargo xtask bundle --sign - >"$RUNS/bundle.log" 2>&1 || { tail -30 "$RUNS/bundle.log"; exit 1; }
  git log -1 --format=%H -- "${APP[@]}" >"$RUNS/bundled-commit"
  exit
fi

[ ! -e "$RUNS/hold" ] || { echo "held: remove verification/runs/hold to start leases"; exit 1; }
lane=${1:?lane} script=${2:?script}
shift 2
commit=$(cat "$RUNS/bundled-commit")
rm -rf "$RUNS/results"
status=0
tools/vm.sh lease "$lane" verification/scripts/lib/guest.sh "$script" "$@" || status=$?
for result in "$RUNS"/results/*.json; do
  [ -e "$result" ] && [ "$(jq -r .pass "$result")" = true ] || continue
  jq --arg commit "$commit" '{commit: $commit, macos, env: "vm", steps, observed, artifacts: ["verification/scripts/" + .artifact, "verification/scripts/lib/drive.py", "verification/scripts/lib/ui.swift"]}' \
    "$result" >"verification/evidence/$(jq -r .slug "$result").json"
done
exit $status
