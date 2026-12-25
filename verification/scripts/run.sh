#!/bin/bash
# Runs a verification script inside a lane and records evidence for what passed.
#   run.sh install <lane>                   bundle this checkout, install it, remember its commit
#   run.sh <lane> <area/script.py> [slug…]  run the script and write verification/evidence
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
RUNS=$ROOT/verification/runs
cd "$ROOT"

app_changes() { git status --porcelain -- crates apple catalog xtask assets Cargo.lock Cargo.toml; }

if [ "${1:-}" = install ]; then
  lane=${2:?lane}
  [ -z "$(app_changes)" ] || { echo "commit the app changes first" >&2; exit 1; }
  ak host gate -- cargo xtask bundle --sign - >"$RUNS/bundle.log" 2>&1 || { tail -30 "$RUNS/bundle.log"; exit 1; }
  tools/vm.sh install "$lane"
  git log -1 --format=%H -- crates apple catalog xtask assets Cargo.lock Cargo.toml >"$RUNS/installed-$lane"
  exit
fi

lane=${1:?lane} script=${2:?script}
shift 2
tools/vm.sh exec "$lane" bash -c '
  source="/Volumes/My Shared Files/repo/verification/scripts/lib/ui.swift"
  mkdir -p ~/v
  cmp -s "$source" ~/v/ui.swift && [ -x ~/v/ui ] || { swiftc -swift-version 5 -suppress-warnings -o ~/v/ui "$source" && cp "$source" ~/v/ui.swift; }'
rm -rf "$RUNS/results"
status=0
tools/vm.sh exec "$lane" env PYTHONPATH="/Volumes/My Shared Files/repo/verification/scripts/lib" PYTHONDONTWRITEBYTECODE=1 LANG=en_US.UTF-8 \
  python3 "/Volumes/My Shared Files/repo/verification/scripts/$script" "$@" || status=$?

commit=$(cat "$RUNS/installed-$lane" 2>/dev/null || true)
mkdir -p verification/evidence
for result in "$RUNS"/results/*.json; do
  [ -e "$result" ] || continue
  [ "$(jq -r .pass "$result")" = true ] || continue
  slug=$(jq -r .slug "$result")
  [ -n "$commit" ] || { echo "no evidence for $slug: use run.sh install first" >&2; continue; }
  jq --arg commit "$commit" '{commit: $commit, macos, env: "vm", steps, observed, artifacts: ["verification/scripts/" + .artifact, "verification/scripts/lib/drive.py", "verification/scripts/lib/ui.swift"]}' \
    "$result" >"verification/evidence/$slug.json"
done
exit $status
