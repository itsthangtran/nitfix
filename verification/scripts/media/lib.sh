# Helpers for the capture, screenshot, audio and clipboard scripts. Source this first.
HERE=/tmp/nitfix/scripts/media
FAILED=0
mkdir -p ~/v
if ! cmp -s "$HERE/drive.swift" ~/v/media-drive.swift; then swiftc -swift-version 5 -suppress-warnings -o ~/v/media-drive "$HERE/drive.swift" && cp "$HERE/drive.swift" ~/v/media-drive.swift; fi
drive() { ~/v/media-drive "$@"; }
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
# axdump <process> [depth]: one line per element, see drive.swift.
axdump() { drive tree "$@"; }
eq() { [ "$1" = "$2" ] || { echo "       got '$1', wanted '$2'"; return 1; }; }
pbcount() { osascript -l JavaScript -e 'ObjC.import("AppKit"); $.NSPasteboard.generalPasteboard.changeCount'; }
# hotkey <slug> <key letter> <key code>: sets control+option+command+<key> and defines press_<slug with underscores>.
hotkey() { nitfixctl hotkey "$1" "ctrl+alt+cmd+$2" || nitfixctl hotkey "$1" "ctrl+opt+cmd+$2"; }
press() { drive key "$1" ctrl opt cmd; }
frame_of() { # frame_of <process> <pattern>: "x y width height" of the first matching element.
  axdump "$1" 12 | grep -m1 -- "$2" | sed -E 's/.*\|(-?[0-9]+),(-?[0-9]+)\|([0-9]+),([0-9]+)\|[^|]*$/\1 \2 \3 \4/'
}
click_on() { read -r x y w h <<<"$(frame_of "$1" "$2")"; [ -n "${h:-}" ] || return 1; drive "${3:-click}" $((x + w / 2)) $((y + h / 2)); }
# Earlier leases can leave windows and settings behind.
rm -f /tmp/nitfix/bad
killall screencaptureui Preview 2>/dev/null
for key in show-thumbnail name showsCursor; do defaults delete com.apple.screencapture $key 2>/dev/null; done
rm -f ~/Desktop/*.png
windows() { osascript -e "with timeout of 5 seconds" -e "tell application \"System Events\" to get {name, position, size} of windows of process \"$1\"" -e "end timeout" 2>&1; }
