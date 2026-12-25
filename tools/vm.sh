#!/bin/bash
# Disposable macOS 27 VMs for proving features. See .claude/skills/verify-nitfix/SKILL.md.
set -euo pipefail

BASE=ghcr.io/cirruslabs/macos-golden-gate-base:latest
GOLDEN=nitfix-golden
ROOT=$(cd "$(dirname "$0")/.." && pwd)
RUNS=$ROOT/verification/runs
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
  mkdir -p "$RUNS"
  nohup tart run --no-graphics --no-audio --dir="repo:$ROOT:ro" --dir="runs:$RUNS" "$1" >"$RUNS/$1.log" 2>&1 &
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
    lane=nitfix-${2:?lane}
    tart list -q | grep -qx "$lane" && { tart stop "$lane" 2>/dev/null || true; tart delete "$lane"; }
    tart clone "$GOLDEN" "$lane"
    start "$lane"
    "$0" install "$2"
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
  *) die "usage: vm.sh golden | up|install|down|doctor <lane> | exec|ctl <lane> <args> | shot <lane> <name>" ;;
esac
