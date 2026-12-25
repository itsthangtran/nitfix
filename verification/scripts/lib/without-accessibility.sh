#!/bin/bash
# without-accessibility.sh <script> [args]: runs one script while Nitfix lacks Accessibility, then gives it back.
# A script that needs the permission for a part of its work sources this and calls `accessibility off` itself.
accessibility() { # accessibility on|off: changes the grant, starts Nitfix again and shows what it reports.
  local value=2 wanted=granted db
  [ "$1" = on ] || { value=0; wanted=missing; }
  while read -r db; do
    sudo sqlite3 -cmd ".timeout 20000" "$db" "UPDATE access SET auth_value = $value WHERE service = 'kTCCServiceAccessibility' AND client LIKE '%nitfix%'"
  done < <(sudo lsof -c tccd -Fn 2>/dev/null | sed -n 's/^n//p' | grep 'TCC.db$' | sort -u)
  sudo killall tccd
  pkill -x nitfix
  sleep 1.5
  open -g /Applications/Nitfix.app
  for _ in $(seq 40); do nitfixctl ping >/dev/null 2>&1 && break; sleep 0.25; done
  ACCESSIBILITY=$(nitfixctl permissions | awk '$2 == "accessibility" { print $1 }')
  echo "Accessibility turned $1, Nitfix reports: $ACCESSIBILITY"
  [ "$ACCESSIBILITY" = granted ] && [ "$wanted" = granted ] || { [ "$ACCESSIBILITY" != granted ] && [ "$wanted" = missing ]; }
}
if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  here=$(cd "$(dirname "$0")/.." && pwd)
  trap 'accessibility on' EXIT
  accessibility off || { echo "FAIL Nitfix still has Accessibility"; exit 1; }
  script=$1; shift
  WITHOUT_ACCESSIBILITY=1 bash "$here/$script" "$@"
  exit $?
fi
