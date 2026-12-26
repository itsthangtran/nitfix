#!/bin/bash
# Logs out of or restarts a VM while Nitfix runs with every fix on. Nitfix must not hold it up and must put
# the macOS setting it changed back. A lease does not survive this, so it holds the lane itself and deletes it after.
#   session-end.sh <lane> <logout|restart>
set -uo pipefail
ROOT=$(cd "$(dirname "$0")/../../.." && pwd)
lane=${1:?lane} way=${2:?logout or restart}
[ -n "${LOCKED:-}" ] || LOCKED=1 exec lockf -k "${TMPDIR:-/tmp}/nitfix-lane-$lane.lock" "$0" "$@"
vm() { timeout "${LIMIT:-10}" "$ROOT/tools/vm.sh" exec "$lane" "$@"; }
trap '"$ROOT/tools/vm.sh" down "$lane" >/dev/null 2>&1' EXIT
"$ROOT/tools/vm.sh" _session "$lane" verification/scripts/lib/guest.sh shell/session-end.py prepare "$way" || exit 1
boot=$(vm sysctl -n kern.bootsessionuuid)
LIMIT=60 vm env PATH=/usr/bin:/bin:/usr/sbin:/sbin OUT=/tmp/nitfix/out bash /tmp/nitfix/scripts/lib/guest.sh shell/session-end.py leave "$way" 2>&1 | tee "$ROOT/verification/runs/session-end-$way.txt"
! grep -q "Failed" "$ROOT/verification/runs/session-end-$way.txt" || exit 1
for _ in $(seq 100); do
  now=$(vm sysctl -n kern.bootsessionuuid 2>/dev/null)
  [ -n "$now" ] && [ "$now" != "$boot" ] && break
  sleep 2
done
[ -n "${now:-}" ] && [ "$now" != "$boot" ] || { echo "FAIL $way: the session never ended"; exit 1; }
sleep 8  # the watcher reads the setting once more after the restart
vm cat /var/tmp/nitfix-session.log | tee "$ROOT/verification/runs/session-end-$way.log"
[ "$way" = restart ] || vm base64 -i /var/tmp/session-end.png | base64 -d >"$ROOT/verification/runs/session-end-logout.png"
# Time, user at the console, whether Nitfix runs, show-thumbnail. "boot" starts the log and marks the restart after it.
# Nitfix does not start again by itself, so what the setting is after the restart was written before the session ended.
awk -v way="$way" '
  $1 == "boot" { boots++; next }
  $2 == "confirmed" { start = $1; next }
  start && !ended && $3 == 0 { ended = $1; where = boots > 1 ? "seen after the restart" : "" }
  start && $3 == 0 { value = $4 }
  start && ended && $3 != 0 { again = 1 }
  END {
    if (!start || !ended || again) { print "FAIL " way ": Nitfix was not seen to end"; exit 1 }
    if (value != 0) { print "FAIL " way ": show-thumbnail stayed " value; exit 1 }
    printf "PASS %s: Nitfix was gone after %.0f s %s and show-thumbnail was back\n", way, ended - start, where
  }' "$ROOT/verification/runs/session-end-$way.log"
