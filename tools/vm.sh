#!/bin/bash
# Disposable macOS 27 VMs for proving features. See .claude/skills/verify-nitfix/SKILL.md.
set -euo pipefail

BASE=ghcr.io/cirruslabs/macos-golden-gate-base:latest
GOLDEN=nitfix-golden
ROOT=$(cd "$(dirname "$0")/.." && pwd)
RUNS=$ROOT/verification/runs
EXCHANGE=${NITFIX_VM_EXCHANGE:-$HOME/.cache/nitfix-vm}
BUNDLE=io.github.itsthangtran.nitfix

die() { echo "vm.sh: $*" >&2; exit 1; }
wait_ready() {
  for _ in $(seq 90); do tart exec "$1" true 2>/dev/null && return; sleep 1; done
  die "$1 did not become ready"
}
halt() {
  tart exec "$1" sudo /sbin/shutdown -h now >/dev/null 2>&1 || true
  for _ in $(seq 60); do
    [ "$(tart get "$1" --format json | jq -r .State)" = stopped ] && return
    sleep 1
  done
  tart stop "$1"
}
start() {
  mkdir -p "$RUNS" "$EXCHANGE/$1"
  nohup tart run --no-graphics --no-audio --no-clipboard --dir="repo:$ROOT:ro" --dir="runs:$RUNS" --dir="exchange:$EXCHANGE/$1" "$1" >"$RUNS/$1.log" 2>&1 &
  wait_ready "$1"
}

case "${1:-}" in
  golden) # Build the image every lane clones: permissions granted, setup prompts gone.
    tart list -q | grep -qx "$GOLDEN" && tart delete "$GOLDEN"
    tart clone "$BASE" "$GOLDEN"
    tart set "$GOLDEN" --cpu 4 --memory 6144
    start "$GOLDEN"
    tart exec "$GOLDEN" bash "/Volumes/My Shared Files/repo/tools/vm-prepare.sh" "$BUNDLE"
    halt "$GOLDEN"
    start "$GOLDEN"
    tart exec "$GOLDEN" osascript \
      -e 'with timeout of 10 seconds' \
      -e 'tell application "Finder" to get name of every disk' \
      -e 'tell application "System Events" to get name of first process whose frontmost is true' \
      -e 'end timeout'
    halt "$GOLDEN"
    ;;
  up) # up <lane>: fresh clone, boot, install build/Nitfix.app.
    "$0" _boot "${2:?lane}"
    "$0" install "$2"
    ;;
  _boot)
    lane=nitfix-$2
    tart list -q | grep -qx "$lane" && { tart stop "$lane" 2>/dev/null || true; tart delete "$lane"; }
    tart clone "$GOLDEN" "$lane"
    [ -z "${DISPLAY_SIZE:-}" ] || tart set "$lane" --display "$DISPLAY_SIZE"
    start "$lane"
    ;;
  install) # install <lane>: replace the app and launch it.
    lane=nitfix-${2:?lane}
    tart exec "$lane" bash -c '
      pkill -x nitfix || true
      sudo rm -rf /Applications/Nitfix.app
      ditto "/Volumes/My Shared Files/repo/build/Nitfix.app" /Applications/Nitfix.app
      open /Applications/Nitfix.app
      for _ in $(seq 40); do /Applications/Nitfix.app/Contents/MacOS/nitfixctl ping && exit 0; sleep 0.25; done
      echo "nitfix did not answer" >&2; exit 1'
    ;;
  lease) # lease <lane> <script> [args]: hold the lane, install this worktree's app with clean settings, run a script in the guest.
    lane=${2:?lane}; script=${3:?script}
    exec lockf -k "${TMPDIR:-/tmp}/nitfix-lane-$lane.lock" "$0" _guard "$lane" "$script" "${@:4}"
    ;;
  release) shift; RELEASE=1 exec "$0" lease "$@" ;; # Like lease, with the zip that cargo xtask dist wrote.
  _guard) # The limit runs inside the lock, so a slow script can never share the lane with the next one.
    shift
    code=0
    timeout -k 5 "${LEASE_SECONDS:-280}" "$0" _session "$@" || code=$?
    tart exec "nitfix-$1" sudo pkill -KILL -f /tmp/nitfix/scripts || true
    [ "$code" != 124 ] || echo "vm.sh: lease hit its time limit" >&2
    exit "$code"
    ;;
  _session)
    lane=nitfix-$2; script=$3; shift 3
    tart exec "$lane" true 2>/dev/null || "$0" _boot "${lane#nitfix-}" # The session installs its own app.
    # A fresh name per lease: the guest caches listings of a reused path.
    lease=lease-$$-$(date +%s)
    rm -rf "$EXCHANGE/$lane"/lease-*
    swap=$EXCHANGE/$lane/$lease
    if [ -n "${RELEASE:-}" ]; then ditto -xk "$(ls -t "$ROOT"/build/dist/Nitfix-*.zip | head -1)" "$swap"; else ditto "$ROOT/build/Nitfix.app" "$swap/Nitfix.app"; fi
    ditto "$ROOT/verification/scripts" "$swap/scripts"
    mkdir "$swap/out"
    tart exec "$lane" bash -ec '
      swap="/Volumes/My Shared Files/exchange/$1"
      pkill -x nitfix || true
      for _ in $(seq 40); do pgrep -x nitfix >/dev/null || break; sleep 0.1; done
      sudo rm -rf /Applications/Nitfix.app /tmp/nitfix "$HOME/Library/Application Support/Nitfix"
      mkdir -p /tmp/nitfix/out
      ditto "$swap/Nitfix.app" /Applications/Nitfix.app
      ditto "$swap/scripts" /tmp/nitfix/scripts
      # tccd pins a grant to the first ad-hoc build it sees; each lease brings another build.
      sudo sqlite3 -cmd ".timeout 20000" "/Library/Application Support/com.apple.TCC/TCC.db" \
        "UPDATE access SET csreq = NULL WHERE client LIKE \"%nitfix%\""
      sudo killall tccd || true
      ctl=/Applications/Nitfix.app/Contents/MacOS/nitfixctl
      # One saved entry keeps the first screen away from scripts that test features. A release starts like new.
      data="$HOME/Library/Application Support/Nitfix"
      [ ! -x "$ctl" ] || { mkdir -p "$data" && echo "{\"chosen\":true}" >"$data/settings.json"; }
      for _ in $(seq 5); do open /Applications/Nitfix.app 2>/dev/null && break; sleep 1; done
      [ -x "$ctl" ] || { sleep 3; pgrep -x nitfix >/dev/null && exit 0; } # A release has no nitfixctl.
      for _ in $(seq 40); do "$ctl" ping >/dev/null 2>&1 && exit 0; sleep 0.25; done
      echo "nitfix did not answer" >&2; exit 1' _ "$lease"
    code=0
    tart exec "$lane" env PATH="/Applications/Nitfix.app/Contents/MacOS:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin" OUT=/tmp/nitfix/out bash "/tmp/nitfix/${script#verification/}" "$@" || code=$?
    mkdir -p "$RUNS"
    tart exec "$lane" ditto /tmp/nitfix/out "/Volumes/My Shared Files/exchange/$lease/out"
    ditto "$swap/out" "$RUNS"
    exit "$code"
    ;;
  exec) lane=nitfix-${2:?lane}; shift 2; exec tart exec "$lane" "$@" ;;
  ctl) lane=nitfix-${2:?lane}; shift 2; exec tart exec "$lane" /Applications/Nitfix.app/Contents/MacOS/nitfixctl "$@" ;;
  shot) # shot <lane> <name>: PNG in verification/runs.
    tart exec "nitfix-${2:?lane}" screencapture -x "/Volumes/My Shared Files/runs/${3:?name}.png"
    echo "$RUNS/$3.png"
    ;;
  down) tart stop "nitfix-${2:?lane}" 2>/dev/null || true; tart delete "nitfix-$2" ;;
  doctor)
    tart list
    tart exec "nitfix-${2:?lane}" bash -c 'sw_vers; csrutil status; /Applications/Nitfix.app/Contents/MacOS/nitfixctl ping; /Applications/Nitfix.app/Contents/MacOS/nitfixctl permissions'
    ;;
  *) die "usage: vm.sh golden | up|install|down|doctor <lane> | lease|release <lane> <script> [args] | exec|ctl <lane> <args> | shot <lane> <name>" ;;
esac
