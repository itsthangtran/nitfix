#!/bin/bash
# Runs a group in a lane and writes evidence for every slug that passed.
#   verification/scripts/input/verify.sh <lane> <group> [slug...]
set -uo pipefail
cd "$(dirname "$0")/../../.."
lane=$1 group=$2; shift 2
rm -f "verification/runs/results-$group.txt"
tools/vm.sh lease "$lane" "verification/scripts/$group/run.sh" "$@"
code=$?
commit=$(git log -1 --format=%H -- crates apple Cargo.lock)
mkdir -p verification/evidence
# What stands in for hardware. These rows count as simulated.
stand_in() {
  case $1 in
    hyper-key) echo "Caps Lock is a posted F18 key, which is what the remap turns it into" ;;
    volume-key-steps) echo "The volume keys are posted key events" ;;
    trackpad-middle-click) echo "The trackpad is a library loaded into Nitfix in the guest, whose copy is signed again for it, that sends made-up finger frames, timed like taps recorded on a MacBook; presses, and the left click macOS adds to a tap, are posted mouse events" ;;
    trackpad-volume) echo "The trackpad is a library loaded into Nitfix in the guest, whose copy is signed again for it, that sends made-up finger frames; Shift is a posted key" ;;
  esac
}
while IFS='|' read -r slug observed; do
  jq -n --arg commit "$commit" --arg slug "$slug" --arg group "$group" --arg observed "$observed" --arg lane "$lane" --arg stand_in "$(stand_in "$slug")" '{
    commit: $commit, macos: "27.3", env: (if $stand_in == "" then "vm" else "simulated" end),
    steps: ([$stand_in | select(. != "")] + ["tools/vm.sh lease \($lane) verification/scripts/\($group)/run.sh \($slug)"]),
    observed: ($observed | gsub(" +"; " ") | rtrimstr(" ")),
    artifacts: ["verification/scripts/\($group)/run.sh", "verification/scripts/input/lib.sh", "verification/scripts/input/ui.m"]
      + (if ($slug | startswith("trackpad")) then ["verification/scripts/input/stand-in.m"] else [] end)
  }' >"verification/evidence/$slug.json"
done <"verification/runs/results-$group.txt"
exit $code
