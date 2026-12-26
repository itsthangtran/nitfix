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
# grant <service> [apple event target]: gives Nitfix and the guest agent a permission the golden VM lacks.
grant() {
  local db kind=NULL id type
  [ -z "${2:-}" ] || kind=0
  db=$(sudo lsof -c tccd -Fn 2>/dev/null | sed -n 's/^n\(.*TCC\.db\)$/\1/p' | sort -u | grep -v '^/Library' | head -1)
  while read -r id type; do
    sudo sqlite3 "$db" ".timeout 20000" "INSERT OR REPLACE INTO access (service, client, client_type, auth_value, auth_reason, auth_version, indirect_object_identifier_type, indirect_object_identifier) VALUES ('kTCCService$1','$id',$type,2,4,1,$kind,'${2:-UNUSED}');"
  done <<CLIENTS
io.github.itsthangtran.nitfix 0
$(readlink -f /opt/homebrew/bin/tart-guest-agent) 1
CLIENTS
  sudo killall tccd; sleep 1
}
# Compares the clipboard without printing what it holds.
clip_is() { [ "$(pbpaste)" = "$1" ] || { echo "       the clipboard holds something else than '$1'"; return 1; }; }
# tray [item]: prints the rows of Nitfix's menu, or clicks one.
tray() {
  local source=/tmp/nitfix/scripts/lib/ui.swift
  if ! cmp -s "$source" ~/v/ui.swift || [ ! -x ~/v/ui ]; then swiftc -swift-version 5 -suppress-warnings -o ~/v/ui "$source" && cp "$source" ~/v/ui.swift; fi
  ~/v/ui tray io.github.itsthangtran.nitfix "$@"
}
# loopback_on <2ch|16ch>...: BlackHole gives the guest inputs, and outputs that can be listened to.
# Left behind it slows the whole lane down, so it goes before the lease limit, also after a hang.
loopback_on() {
  local name
  trap loopback_off EXIT; trap "exit 1" HUP INT TERM
  (sleep 220; echo "  BAD  the script ran out of time"; kill -TERM $$; pkill -KILL -f media-drive) & GUARD=$!
  for name in "$@"; do
    [ -f ~/v/BlackHole$name.pkg ] || cp "$(HOMEBREW_NO_AUTO_UPDATE=1 brew fetch --cask blackhole-$name >/dev/null 2>&1; brew --cache --cask blackhole-$name)" ~/v/BlackHole$name.pkg
    sudo installer -pkg ~/v/BlackHole$name.pkg -target / >/dev/null
  done
  sudo killall coreaudiod; until_true 20 has_loopback || { echo "  BAD  no loopback device"; exit 1; }; sleep 1
}
has_loopback() { drive outputs | grep -q "BlackHole 2ch"; }
loopback_off() { trap - EXIT; [ -z "${GUARD:-}" ] || kill $GUARD 2>/dev/null; sudo rm -rf /Library/Audio/Plug-Ins/HAL/BlackHole*.driver; sudo killall coreaudiod; sleep 2; }
device() { drive outputs | awk -v name="$1" 'index($0, name) {print $1; exit}'; }
# A script that was killed may have left the drivers behind.
if ls /Library/Audio/Plug-Ins/HAL/BlackHole*.driver >/dev/null 2>&1; then loopback_off; fi
# lock and unlock the guest. Posted keys only reach the password field after a click.
locked() { [ "$(drive locked)" = 1 ]; }; unlocked() { ! locked; }
lock() { drive key 12 cmd ctrl; until_true 10 locked; }
unlock() { caffeinate -u -t 5 & sleep 2; for try in 1 2 3; do drive click 512 600; sleep 1; for code in 0 2 46 34 45 36; do drive key $code; sleep 0.1; done; until_true 6 unlocked && return; done; return 1; }
