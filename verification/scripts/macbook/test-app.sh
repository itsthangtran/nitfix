#!/bin/bash
# The test copy of Nitfix with the harness (harness.m) for the unattended pass. tools/host.sh calls this.
#   test-app.sh pack <Nitfix.app> <folder>   a copy that accepts the harness, and the library beside it
#   test-app.sh start <library>              start ~/Applications/Nitfix.app with the library
#   test-app.sh pass [slug...]               run pass.py
#   test-app.sh stop                         put saved settings back and remove the harness folder
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
APP=$HOME/Applications/Nitfix.app
FOLDER=$HOME/.cache/nitfix-run/harness

case "${1:-}" in
  pack)
    mkdir -p "$3"
    ditto "$2" "$3/Nitfix.app"
    # A build with the hardened runtime refuses the library. The permission belongs to this signature.
    codesign --force --sign - --preserve-metadata=identifier,entitlements "$3/Nitfix.app"
    clang -dynamiclib -fobjc-arc -Wall -Wno-deprecated-declarations -framework AppKit -framework ApplicationServices -o "$3/harness.dylib" "$HERE/harness.m"
    codesign --force --sign - "$3/harness.dylib"
    ;;
  start)
    (umask 077; mkdir -p "$FOLDER")
    chmod 700 "$FOLDER"
    pkill -x nitfix || true
    for _ in $(seq 40); do pgrep -x nitfix >/dev/null || break; sleep 0.25; done
    ditto "$2" "$FOLDER/harness.dylib"
    open -g --env DYLD_INSERT_LIBRARIES="$FOLDER/harness.dylib" --env NITFIX_HARNESS="$FOLDER/socket" "$APP"
    for _ in $(seq 40); do [ -S "$FOLDER/socket" ] && "$APP/Contents/MacOS/nitfixctl" ping 2>/dev/null && exit 0; sleep 0.25; done
    echo "test-app.sh: Nitfix did not answer" >&2; exit 1
    ;;
  pass) shift; PYTHONDONTWRITEBYTECODE=1 exec python3 -u "$HERE/pass.py" "$@" ;;
  stop)
    [ ! -f "$FOLDER/saved.json" ] || PYTHONDONTWRITEBYTECODE=1 python3 "$HERE/pass.py" restore
    pkill -x nitfix || true
    rm -rf "$FOLDER"
    ;;
  *) echo "usage: test-app.sh pack | start | pass | stop" >&2; exit 2 ;;
esac
