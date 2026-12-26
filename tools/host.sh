#!/bin/bash
# Runs build/Nitfix.app on this Mac for the hardware session, and removes every trace of it after.
# Only with the owner of the Mac around: see docs/hardware-session.md.
#   host.sh install | ctl <args> | uninstall
#   host.sh test-install | pass [slug...]      a test copy that a script can drive, see verification/scripts/macbook
#   host.sh on <ssh host> <any of the above>   the same on another Mac; both installs copy the app there first
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
BUNDLE=io.github.itsthangtran.nitfix
APP=$HOME/Applications/Nitfix.app
SUPPORT="$HOME/Library/Application Support/Nitfix"
MARK=$HOME/.cache/nitfix-run/host-install
TEST=$ROOT/verification/scripts/macbook/test-app.sh
ctl() { "$APP/Contents/MacOS/nitfixctl" "$@"; }

case "${1:-}" in
  install | test-install)
    # Someone who uses Nitfix keeps their copy and settings.
    [ -f "$MARK" ] || for path in "$APP" /Applications/Nitfix.app "$SUPPORT"; do
      [ ! -e "$path" ] || { echo "host.sh: $path is not from this script" >&2; exit 1; }
    done
    mkdir -p "$(dirname "$MARK")" "$HOME/Applications"
    if [ "$1" = test-install ]; then
      # macOS ties the permission to this exact copy, so a second call only brings new test scripts.
      if [ "$(cat "$MARK" 2>/dev/null)" != test ] || [ ! -d "$APP" ]; then
        pkill -x nitfix || true
        rm -rf "$APP"
        ditto "$ROOT/build/Nitfix.app" "$APP"
        echo test >"$MARK"
      fi
      exec "$TEST" start "$ROOT/build/harness.dylib"
    fi
    : >"$MARK"
    pkill -x nitfix || true
    rm -rf "$APP"
    ditto "$ROOT/build/Nitfix.app" "$APP"
    open -g "$APP"
    for _ in $(seq 40); do ctl ping 2>/dev/null && exit 0; sleep 0.25; done
    echo "host.sh: Nitfix did not answer" >&2; exit 1
    ;;
  ctl) shift; ctl "$@" ;;
  pass)
    [ "$(cat "$MARK" 2>/dev/null)" = test ] || { echo "host.sh: run test-install first" >&2; exit 1; }
    shift; exec "$TEST" pass "$@"
    ;;
  on)
    host=${2:?ssh host}; shift 2
    case "$1" in
      install | test-install)
        stage=$ROOT
        if [ "$1" = test-install ]; then
          stage=$(mktemp -d)
          trap 'rm -rf "$stage"' EXIT
          mkdir -p "$stage/verification"
          "$TEST" pack "$ROOT/build/Nitfix.app" "$stage/build"
          ditto "$ROOT/tools/host.sh" "$stage/tools/host.sh"
          ditto "$ROOT/verification/scripts" "$stage/verification/scripts"
        fi
        # The old copy stays until the new one is complete, because only it can uninstall.
        ssh "$host" 'rm -rf ~/.cache/nitfix-host.new && mkdir -p ~/.cache/nitfix-host.new'
        tar -C "$stage" --no-xattrs -cf - build/Nitfix.app $([ "$1" = install ] || echo build/harness.dylib) tools/host.sh verification/scripts | ssh "$host" 'tar -C ~/.cache/nitfix-host.new -xf -'
        ssh "$host" 'rm -rf ~/.cache/nitfix-host && mv ~/.cache/nitfix-host.new ~/.cache/nitfix-host'
        ;;
    esac
    code=0
    # With a terminal, the pass on the other side ends and cleans up when the connection does.
    ssh $([ "$1" != pass ] || echo -tt) "$host" "~/.cache/nitfix-host/tools/host.sh $(printf '%q ' "$@")" || code=$?
    if [ "$1" = pass ]; then
      mkdir -p "$ROOT/verification/runs"
      ssh "$host" 'cat ~/.cache/nitfix-run/harness/results.json' >"$ROOT/verification/runs/macbook-pass.json"
    fi
    [ "$1" != uninstall ] || [ "$code" != 0 ] || ssh "$host" 'rm -rf ~/.cache/nitfix-host'
    exit "$code"
    ;;
  uninstall)
    [ -f "$MARK" ] || { echo "host.sh: nothing was installed by this script" >&2; exit 1; }
    ctl list | awk '$1 == "on" { print $2 }' | while read -r slug; do ctl disable "$slug"; done || true
    [ "$(cat "$MARK")" != test ] || "$TEST" stop
    pkill -x nitfix || true
    for _ in $(seq 40); do pgrep -x nitfix >/dev/null || break; sleep 0.25; done
    rm -rf "$APP" "$SUPPORT" "$MARK"
    defaults delete "$BUNDLE" 2>/dev/null || true
    tccutil reset All "$BUNDLE" >/dev/null 2>&1 || true
    ;;
  *) echo "usage: host.sh install | test-install | pass | ctl <args> | uninstall | on <ssh host> …" >&2; exit 2 ;;
esac
