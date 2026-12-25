#!/bin/bash
# Runs build/Nitfix.app on this Mac for the hardware session, and removes every trace of it after.
# Only with the owner of the Mac around: see docs/hardware-session.md.
#   host.sh install | ctl <args> | uninstall
#   host.sh on <ssh host> <any of the above>   the same on another Mac; install copies the app there first
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
BUNDLE=io.github.itsthangtran.nitfix
APP=$HOME/Applications/Nitfix.app
SUPPORT="$HOME/Library/Application Support/Nitfix"
MARK=$HOME/.cache/nitfix-run/host-install
ctl() { "$APP/Contents/MacOS/nitfixctl" "$@"; }

case "${1:-}" in
  install)
    # Someone who uses Nitfix keeps their copy and settings.
    [ -f "$MARK" ] || for path in "$APP" /Applications/Nitfix.app "$SUPPORT"; do
      [ ! -e "$path" ] || { echo "host.sh: $path is not from this script" >&2; exit 1; }
    done
    mkdir -p "$(dirname "$MARK")" "$HOME/Applications"
    touch "$MARK"
    pkill -x nitfix || true
    rm -rf "$APP"
    ditto "$ROOT/build/Nitfix.app" "$APP"
    open -g "$APP"
    for _ in $(seq 40); do ctl ping 2>/dev/null && exit 0; sleep 0.25; done
    echo "host.sh: Nitfix did not answer" >&2; exit 1
    ;;
  ctl) shift; ctl "$@" ;;
  on)
    host=${2:?ssh host}; shift 2
    if [ "$1" = install ]; then
      ssh "$host" 'rm -rf ~/.cache/nitfix-host && mkdir -p ~/.cache/nitfix-host'
      tar -C "$ROOT" --no-xattrs -cf - build/Nitfix.app tools/host.sh verification/scripts | ssh "$host" 'tar -C ~/.cache/nitfix-host -xf -'
    fi
    ssh "$host" "~/.cache/nitfix-host/tools/host.sh $(printf '%q ' "$@")"
    [ "$1" != uninstall ] || ssh "$host" 'rm -rf ~/.cache/nitfix-host'
    ;;
  uninstall)
    [ -f "$MARK" ] || { echo "host.sh: nothing was installed by this script" >&2; exit 1; }
    ctl list | awk '$1 == "on" { print $2 }' | while read -r slug; do ctl disable "$slug"; done || true
    pkill -x nitfix || true
    for _ in $(seq 40); do pgrep -x nitfix >/dev/null || break; sleep 0.25; done
    rm -rf "$APP" "$SUPPORT" "$MARK"
    defaults delete "$BUNDLE" 2>/dev/null || true
    tccutil reset All "$BUNDLE" >/dev/null 2>&1 || true
    ;;
  *) echo "usage: host.sh install | ctl <args> | uninstall | on <ssh host> …" >&2; exit 2 ;;
esac
