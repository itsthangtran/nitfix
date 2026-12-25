#!/bin/bash
# evidence.sh <log> <script> <commit> <slug> [screenshot note]: writes evidence only when the log has passes and no failure for the slug.
log=$1 script=$2 commit=$3 slug=$4 note=${5:-}
passes=$(grep -c "^PASS $slug:" "$log")
if [ "$passes" = 0 ] || grep -q "^FAIL $slug:" "$log"; then echo "$slug not proven in $log" >&2; exit 1; fi
grep "^PASS $slug:" "$log" | sed "s/^PASS $slug: //; s|/Users/[a-z]*/|~/|g" | jq -Rn --arg commit "$commit" --arg script "$script" --arg note "$note" \
  '[inputs] as $lines | {commit: $commit, macos: "27.3", env: "vm", steps: ($lines | map(sub(" \\[.*$"; ""))),
    observed: (($lines | join("; ")) + (if $note == "" then "" else ". " + $note end)), artifacts: [$script]}' \
  >"$(dirname "$0")/../../evidence/$slug.json" && echo "wrote $slug"
