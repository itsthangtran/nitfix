# Helpers for the capture, screenshot and audio scripts. Source this first.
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
# hotkey <slug> <key letter>: turns an action on with control+option+command+<key>; press <key code> presses it.
hotkey() { nitfixctl enable "$1"; nitfixctl hotkey "$1" "ctrl+alt+cmd+$2" || nitfixctl hotkey "$1" "ctrl+opt+cmd+$2"; }
press() { drive key "$1" ctrl opt cmd; }
click_on() { # click_on <process> <pattern>: the middle of the first matching element.
  read -r x y w h <<<"$(axdump "$1" 12 | grep -m1 -- "$2" | sed -nE 's/.*\|(-?[0-9]+),(-?[0-9]+)\|([0-9]+),([0-9]+)\|[^|]*$/\1 \2 \3 \4/p')"
  [ -n "${h:-}" ] || return 1; drive click $((x + w / 2)) $((y + h / 2))
}
# Compares the clipboard without printing what it holds.
clip_is() { [ "$(pbpaste)" = "$1" ] || { echo "       the clipboard holds something else than '$1'"; return 1; }; }
clip_has() { pbpaste | grep -qF -- "$1"; }
# show_sample <text in the code>: draws sample.js and opens it in Preview; select_sample drags over it.
show_sample() {
  osascript -l JavaScript /tmp/nitfix/scripts/screen-capture/sample.js /tmp/sample.png "$1"; open -a Preview /tmp/sample.png; sleep 4
  read -r left top width height <<<"$(osascript -e 'tell application "System Events" to tell process "Preview" to get {position, size} of window 1' | tr -d ,)"
}
select_sample() { sleep 1.2; drive drag $((left + 8)) $((top + 60)) $((left + width - 8)) $((top + height - 8)); }
log_tail() { log show --last 4m --predicate 'process == "nitfix" AND subsystem CONTAINS "nitfix"' --style compact | tail -"${1:-8}"; }
# tray [item]: prints the rows of Nitfix's menu, or clicks one.
tray() {
  local source=/tmp/nitfix/scripts/lib/ui.swift
  if ! cmp -s "$source" ~/v/ui.swift || [ ! -x ~/v/ui ]; then swiftc -swift-version 5 -suppress-warnings -o ~/v/ui "$source" && cp "$source" ~/v/ui.swift; fi
  ~/v/ui tray io.github.itsthangtran.nitfix "$@"
}
# Ends Nitfix the way a person does, or without warning, and starts it again.
answers() { nitfixctl ping >/dev/null 2>&1; }
ended() { ! pgrep -x nitfix >/dev/null; }
quit_nitfix() { tray "Quit Nitfix" >/dev/null; until_true 10 ended || echo "  BAD  Nitfix did not quit"; }
start_nitfix() { open -a Nitfix; until_true 15 answers; sleep 2; }
crash_nitfix() { pkill -9 -x nitfix; until_true 5 ended; sleep 1; start_nitfix; }
# loopback_on: BlackHole gives the guest a microphone. Left behind it slows the whole lane down,
# so it goes before the lease limit, also after a hang.
loopback_on() {
  trap loopback_off EXIT; trap "exit 1" HUP INT TERM
  (sleep 220; echo "  BAD  the script ran out of time"; kill -TERM $$; pkill -KILL -f media-drive) & GUARD=$!
  [ -f ~/v/BlackHole.pkg ] || cp "$(HOMEBREW_NO_AUTO_UPDATE=1 brew fetch --cask blackhole-2ch >/dev/null 2>&1; brew --cache --cask blackhole-2ch)" ~/v/BlackHole.pkg
  sudo installer -pkg ~/v/BlackHole.pkg -target / >/dev/null
  sudo killall coreaudiod; until_true 20 has_loopback || { echo "  BAD  no loopback device"; exit 1; }; sleep 1
}
has_loopback() { drive outputs | grep -q "BlackHole 2ch"; }
loopback_off() { trap - EXIT; [ -z "${GUARD:-}" ] || kill $GUARD 2>/dev/null; sudo rm -rf /Library/Audio/Plug-Ins/HAL/BlackHole*.driver; sudo killall coreaudiod; sleep 2; }

# The guest agent's own question about screen recording covers the middle of the screen.
allow_agent() { osascript -e 'tell application "System Events" to tell process "UserNotificationCenter" to click button "Allow" of window 1' >/dev/null 2>&1; }
screencapture -x /tmp/prompt.png; until_true 3 allow_agent

# Earlier leases can leave windows, settings and drivers behind.
rm -f /tmp/nitfix/bad
killall screencaptureui Preview 2>/dev/null
for key in show-thumbnail name target-screenshot; do defaults delete com.apple.screencapture $key 2>/dev/null; done
rm -f ~/Desktop/*.png
if ls /Library/Audio/Plug-Ins/HAL/BlackHole*.driver >/dev/null 2>&1; then loopback_off; fi
