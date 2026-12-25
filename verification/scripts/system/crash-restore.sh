#!/bin/bash
# Nitfix is killed while a feature has changed a macOS setting, then starts again without the permission the feature
# needs: the setting must come back although the feature cannot run.
source "$(dirname "$0")/../lib/without-accessibility.sh"
failed=0
setting() { defaults read -g NSDragAndDropTextDelay 2>/dev/null || echo "not set"; }
check() { # check <what> <expected> <seconds>
  local now
  for _ in $(seq $(($3 * 4))); do now=$(setting); [ "$now" = "$2" ] && break; sleep 0.25; done
  if [ "$now" = "$2" ]; then echo "PASS $1: $now"; else echo "FAIL $1: $now, expected $2"; failed=1; fi
}
trap 'accessibility on; nitfixctl disable block-text-drag' EXIT
before=$(setting)
nitfixctl enable block-text-drag
check "turned on" 100000 5
pkill -KILL -x nitfix
sleep 1
pgrep -x nitfix && { echo "FAIL Nitfix still runs"; failed=1; }
check "left behind by the crash" 100000 1
accessibility off || { echo "FAIL Nitfix still has Accessibility"; exit 1; }
check "started without Accessibility" "$before" 5
nitfixctl list | grep block-text-drag
accessibility on || { echo "FAIL Accessibility did not come back"; exit 1; }
check "started with Accessibility again" 100000 5
nitfixctl disable block-text-drag
check "turned off" "$before" 5
exit $failed
