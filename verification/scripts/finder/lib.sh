# Shared by the Finder scripts. Source it; every check prints PASS or FAIL with its slug.
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
W=$HOME/nitfix-finder
FAILED=0
input() { osascript -l JavaScript "$HERE/input.js" "$@"; }
key() { input key "$@"; sleep "${WAIT:-0.6}"; }
on() { nitfixctl enable "$1" >/dev/null && sleep 0.8; }
off() { nitfixctl disable "$1" >/dev/null && sleep 0.4; }
opt() { nitfixctl options "$1" "$2" >/dev/null && sleep 0.5; }
shot() { screencapture -x "$OUT/$1.png"; }
# is <slug> <what> <expected> <actual>
is() {
  if [ "$3" = "$4" ]; then echo "PASS $1: $2 [$4]"; else echo "FAIL $1: $2: expected [$3], got [$4]"; FAILED=1; shot "fail-$1-$RANDOM"; fi
}
finder() { osascript -e 'with timeout of 10 seconds' -e "tell application \"Finder\" to $1" -e 'end timeout' 2>&1; }
fresh() { rm -rf "$W"; mkdir -p "$W/sub/deep"; echo a >"$W/a.txt"; echo b >"$W/b.txt"; echo c >"$W/a much longer file name that needs a wide column.txt"; }
# window <folder> [view]
window() {
  osascript - "$1" "${2:-list view}" >/dev/null <<'S'
on run argv
  tell application "Finder"
    activate
    close every Finder window
    set w to make new Finder window to (POSIX file (item 1 of argv) as alias)
    set bounds of w to {20, 60, 1000, 600}
    if item 2 of argv is "column view" then set current view of w to column view
    if item 2 of argv is "list view" then set current view of w to list view
    if item 2 of argv is "icon view" then set current view of w to icon view
  end tell
end run
S
  sleep 0.8
}
go() { osascript -e 'on run argv' -e 'tell application "Finder" to set target of front Finder window to (POSIX file (item 1 of argv) as alias)' -e 'end run' "$1" >/dev/null; sleep 0.6; }
pick() {
  osascript - "$@" >/dev/null <<'S'
on run argv
  tell application "Finder"
    set found to {}
    repeat with one in argv
      set end of found to (POSIX file (contents of one)) as alias
    end repeat
    select found
  end tell
end run
S
  sleep 0.4
}
picked() {
  osascript <<'S' | grep -v "^$" | sort | tr '\n' ',' | sed 's/,$//'
tell application "Finder" to set found to selection as alias list
set out to ""
repeat with one in found
  tell application "Finder" to set out to out & (name of one) & linefeed
end repeat
return out
S
}
folder() { finder 'POSIX path of (target of front Finder window as alias)'; }
windows() { finder 'count Finder windows'; }
front() { osascript -e 'tell application "System Events" to get bundle identifier of first process whose frontmost is true'; }
focus() { osascript -e 'tell application "System Events" to tell process "Finder" to get value of attribute "AXRole" of (value of attribute "AXFocusedUIElement")' 2>&1; }
files() { ls "$1" | tr '\n' ',' | sed 's/,$//'; }
# Compares without printing, because the clipboard may hold text this script did not set.
same() { [ "$1" = "$2" ] && echo yes || echo no; }
finish() { finder 'close every Finder window' >/dev/null; rm -rf "$W"; exit "$FAILED"; }
# ui <command>: the accessibility driver of lib/ui.swift, built once per VM.
ui() {
  local source=$HERE/../lib/ui.swift
  mkdir -p ~/v
  cmp -s "$source" ~/v/ui.swift && [ -x ~/v/ui ] || { swiftc -swift-version 5 -suppress-warnings -o ~/v/ui "$source" && cp "$source" ~/v/ui.swift; }
  ~/v/ui "$@"
}
# Another run may have left the display asleep, alerts on screen, or Mission Control open.
caffeinate -u -t 1
caffeinate -d -w $$ >/dev/null 2>&1 &
sleep 1; killall UserNotificationCenter 2>/dev/null; sleep 0.5; input key 53; sleep 0.8
open -a Finder; sleep 0.8
if [ "$(front)" != com.apple.finder ]; then echo "BLOCKED: Finder cannot come to the front, the session is locked or asleep"; shot blocked; exit 3; fi
nitfixctl permissions | head -3
