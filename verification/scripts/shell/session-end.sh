#!/bin/bash
# Runs on the host: logs out of and restarts a VM, which no lease survives, then makes the lane a fresh clone.
#   session-end.sh <lane> <"Log Out*"|"Restart…"> <on|off>   off measures the same without Nitfix running
set -uo pipefail
ROOT=$(cd "$(dirname "$0")/../../.." && pwd)
lane=${1:?lane} row=${2:?row} on=${3:?on or off}
[ -n "${LOCKED:-}" ] || LOCKED=1 exec lockf -k "${TMPDIR:-/tmp}/nitfix-lane-$lane.lock" "$0" "$@"
vm() { "$ROOT/tools/vm.sh" exec "$lane" "$@"; }
guest="/tmp/nitfix/scripts/lib/guest.sh"
"$ROOT/tools/vm.sh" _session "$lane" verification/scripts/lib/guest.sh shell/session-end.py prepare "$on" || exit 1
boot=$(vm sysctl -n kern.bootsessionuuid)
timeout 60 "$ROOT/tools/vm.sh" exec "$lane" env PATH=/Applications/Nitfix.app/Contents/MacOS:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin OUT=/tmp/nitfix/out bash "$guest" shell/session-end.py leave "$row" 2>&1 | tee /tmp/nitfix-leave.txt
! grep -q "no menu row\|did not open" /tmp/nitfix-leave.txt || exit 1
for _ in $(seq 100); do
  now=$(timeout 5 "$ROOT/tools/vm.sh" exec "$lane" sysctl -n kern.bootsessionuuid 2>/dev/null)
  [ -n "$now" ] && [ "$now" != "$boot" ] && break
  sleep 2
done
[ "${now:-}" != "$boot" ] || echo "the Mac never restarted"
sleep 12
vm cat /var/tmp/nitfix-session.log
vm bash -c 'pgrep -x nitfix >/dev/null && echo "Nitfix runs again" || echo "Nitfix does not run"'
