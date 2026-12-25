# Helpers for the capture, screenshot, audio and clipboard scripts. Source this first.
HERE=/tmp/nitfix/scripts/media
FAILED=0
drive() { osascript -l JavaScript "$HERE/drive.js" "$@"; }
pass() { echo "PASS $1"; }
fail() { echo "FAIL $1: $2"; FAILED=1; }
# check <slug> <what> <command...>: collects failures per slug, verdict <slug> prints the result.
check() {
  local slug=$1 what=$2; shift 2
  if "$@"; then echo "  ok   $slug: $what"; else echo "  BAD  $slug: $what"; echo "$slug" >>/tmp/nitfix/bad; fi
}
verdict() { if grep -qx "$1" /tmp/nitfix/bad 2>/dev/null; then fail "$1" "see BAD lines"; else pass "$1"; fi; }
# until_true <seconds> <command...>
until_true() { local end=$((SECONDS + $1)); shift; until "$@"; do [ $SECONDS -lt $end ] || return 1; sleep 0.3; done; }
shot() { screencapture -x "$OUT/$1.png"; }
# axdump <process>: role, subrole, description, title, identifier, position and size of every element.
axdump() { osascript -l JavaScript "$HERE/axdump.js" "$@"; }
eq() { [ "$1" = "$2" ] || { echo "       got '$1', wanted '$2'"; return 1; }; }
