#!/bin/bash
# Runs a group in a lane and writes evidence for every slug that passed.
#   verification/scripts/input/verify.sh <lane> <group> [slug...]
set -uo pipefail
cd "$(dirname "$0")/../../.."
lane=$1 group=$2; shift 2
rm -f "verification/runs/results-$group.txt"
timeout 280 tools/vm.sh lease "$lane" "verification/scripts/$group/run.sh" "$@"
code=$?
commit=$(git log -1 --format=%H -- crates apple Cargo.lock)
mkdir -p verification/evidence
while IFS='|' read -r slug observed; do
  jq -n --arg commit "$commit" --arg slug "$slug" --arg group "$group" --arg observed "$observed" '{
    commit: $commit, macos: "27.3", env: "vm",
    steps: ["tools/vm.sh lease b verification/scripts/\($group)/run.sh \($slug)"],
    observed: ($observed | gsub(" +"; " ") | rtrimstr(" ")),
    artifacts: ["verification/scripts/\($group)/run.sh", "verification/scripts/input/lib.sh", "verification/scripts/input/ui.m"]
  }' >"verification/evidence/$slug.json"
done < <(grep -v '^hyper-key|' "verification/runs/results-$group.txt")
exit $code
