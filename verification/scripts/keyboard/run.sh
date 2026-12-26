#!/bin/bash
GROUP=keyboard
. "$(dirname "$0")/../input/lib.sh"

SPOTLIGHT='^(Siri[^|]*|Spotlight)\|[^|]*\|23\|[0-9]{3,}\|'
spotlight_tree() { "$UI" tree com.apple.campo 7; "$UI" tree com.apple.Spotlight 7; }

# tab <slug> <key code> <key> <what the search field of this tab says>
tab() {
  begin "$1"
  nitfixctl enable "$1"; nitfixctl hotkey "$1" "cmd+ctrl+alt+$3"
  check "Spotlight was closed" not window "$SPOTLIGHT"
  "$UI" key "$2" cmd+ctrl+alt
  check "The shortcut opened Spotlight" within 6 window "$SPOTLIGHT"
  sleep 1.8; spotlight_tree >"$OUT/$1.txt"; screencapture -x "$OUT/$1.png"
  check "It showed the tab with “$4”" grep -q "SpotlightSearchField PlaceholderValue=$4 " "$OUT/$1.txt"
  "$UI" key "$2" cmd+ctrl+alt
  check "The shortcut closed it again" within 5 not window "$SPOTLIGHT"
  off "$1"; "$UI" key "$2" cmd+ctrl+alt; sleep 1.5
  check "Once off, the shortcut opened nothing" not window "$SPOTLIGHT"
  finish
  "$UI" key 53; sleep 0.5
}
wants spotlight-apps && tab spotlight-apps 18 1 Applications
wants spotlight-files && tab spotlight-files 19 2 Files
wants spotlight-actions && tab spotlight-actions 20 3 Actions
wants spotlight-clipboard && tab spotlight-clipboard 21 4 Clipboard

if wants disable-command-tab; then
  begin disable-command-tab
  open_text; open -a Finder; within 5 in_front com.apple.finder; sleep 0.7
  "$UI" tab 100
  check "Command+Tab switched from Finder to TextEdit" within 3 in_front com.apple.TextEdit
  nitfixctl enable disable-command-tab; sleep 0.3
  "$UI" windows >"$OUT/before-tab.txt"
  "$UI" tab 900 & sleep 0.6; "$UI" windows >"$OUT/during-tab.txt"; wait $!; sleep 0.6
  check "With the feature on, TextEdit stayed in front" in_front com.apple.TextEdit
  check "No switcher window appeared" same "$(wc -l <"$OUT/during-tab.txt")" "$(wc -l <"$OUT/before-tab.txt")"
  "$UI" type abc; sleep 0.5
  check "Typing still worked" same "$(typed)" abc
  nitfixctl disable disable-command-tab; sleep 0.3; "$UI" tab 100
  check "Once off, Command+Tab switched to Finder again" within 3 in_front com.apple.finder
  finish; pkill -x TextEdit
fi

if wants shortcut-sounds; then
  begin shortcut-sounds
  playing() { lsof -p "$(pgrep -x nitfix)" 2>/dev/null | grep -q "Sounds/$1.aiff"; }
  open_text
  nitfixctl set shortcut-sounds '{"shortcut-1":{"key":0,"mods":{"command":true}},"sound-1":"Submarine"}'; nitfixctl enable shortcut-sounds
  "$UI" type abc
  check "No sound played while typing" not playing Submarine
  "$UI" listen >"$OUT/sound-keys.txt" & listener=$!; sleep 0.7
  "$UI" key 0 cmd
  check "Command+A opened the sound Submarine" within 2 playing Submarine
  kill $listener
  check "Apps still got Command+A" has "down 0 100000" "$(cat "$OUT/sound-keys.txt")"
  nitfixctl run shortcut-sounds --args '{"preview":"Glass"}' >/dev/null
  check "Preview played Glass" within 2 playing Glass
  nitfixctl disable shortcut-sounds; sleep 2; "$UI" key 0 cmd; sleep 0.4
  check "Once off, the shortcut played nothing" not playing Submarine
  finish; pkill -x TextEdit
fi

if wants shortcut-inspector; then
  begin shortcut-inspector
  stand_in HotkeyOwner app-hotkey; stand_in IdleApp app-idle; open_text
  nitfixctl enable shortcut-inspector
  check "Detection started" same "$(nitfixctl run shortcut-inspector --args '{"state":"on"}')" on
  sleep 3; "$UI" key 40 cmd+ctrl+alt; sleep 1.2
  found=$(nitfixctl run shortcut-inspector --args '{"result":true}'); echo "$found" >"$OUT/inspector-app.json"
  check "It read the pressed keys" has '"combo":"⌃⌥⌘K"' "$found"
  check "It named the app that owns them" has '"bundle":"test.HotkeyOwner"' "$found"
  check "It did not name an app that owns nothing" not grep -q test.IdleApp <<<"$found"
  sleep 1; "$UI" key 49 cmd; sleep 1.2; "$UI" key 53
  found=$(nitfixctl run shortcut-inspector --args '{"result":true}'); echo "$found" >"$OUT/inspector-system.json"
  check "It named Show Spotlight search for Command+Space" has "Show Spotlight search" "$found"
  check "Detection stopped" same "$(nitfixctl run shortcut-inspector --args '{"state":"off"}')" off
  "$UI" key 40 cmd+ctrl+alt; sleep 1
  check "Once stopped, a press changed nothing" same "$(nitfixctl run shortcut-inspector --args '{"result":true}')" "$found"
  nitfixctl run shortcut-inspector --args '{"copy":"test.HotkeyOwner"}'
  check "Copy put the bundle id on the clipboard" same "$(pbpaste)" test.HotkeyOwner
  finish; pkill -x HotkeyOwner; pkill -x IdleApp; pkill -x TextEdit
fi

# Caps Lock is a posted F18 key here: a VM has no key to press, and F18 is what the remap makes of it.
if wants hyper-key; then
  begin hyper-key
  mapped() { hidutil property --get UserKeyMapping | grep -q 30064771129; }
  check "Caps Lock was not remapped" not mapped
  nitfixctl enable hyper-key; sleep 0.5
  check "Caps Lock became F18" mapped
  open_text
  "$UI" listen >"$OUT/hyper-tap.txt" & listener=$!; sleep 0.7
  "$UI" key 79; sleep 0.3; "$UI" key 79; sleep 0.5; kill $listener
  check "Two taps alone reached no app" same "$(cat "$OUT/hyper-tap.txt")" ""
  "$UI" type x; "$UI" key 79; "$UI" type yz; sleep 0.5
  check "Typing after a tap stayed lower case: no Caps Lock and no modifier" grep -q "^[Xx]yz$" <<<"$(typed)"
  "$UI" listen >"$OUT/hyper-keys.txt" & listener=$!; sleep 0.7
  "$UI" keydown 79; "$UI" key 17; "$UI" keyup 79; "$UI" key 17; sleep 0.5; kill $listener
  check "T got all four modifiers while held and none after" same "$(tr '\n' ' ' <"$OUT/hyper-keys.txt")" "down 17 1e0000 up 17 1e0000 down 17 0 up 17 0 "
  pkill -9 -x nitfix; sleep 0.5; open /Applications/Nitfix.app; within 10 nitfixctl ping >/dev/null
  nitfixctl disable hyper-key; sleep 0.5
  check "After a crash and turning it off, Caps Lock was not remapped" not mapped
  finish; pkill -x TextEdit
fi

# The volume keys are posted events; macOS changes the volume and CoreAudio tells it.
if wants volume-key-steps; then
  begin volume-key-steps
  # after <start> <code> [alt]: the volume in 64ths after one press from <start>
  after() { "$UI" volume "$1"; sleep 0.3; "$UI" media "$2" "${3:-none}"; sleep 0.7; "$UI" volume; }
  "$UI" volume >"$OUT/volume-before.txt"
  check "Without the feature a press is a full step of 4/64" same "$(after 32 0)$(after 32 1)" 36.028.0
  nitfixctl set volume-key-steps '{"step":"half"}'; nitfixctl enable volume-key-steps
  check "Half: up and down move by 2/64" same "$(after 32 0)$(after 32 1)" 34.030.0
  check "Half: Option gives the full step both ways" same "$(after 32 0 alt)$(after 32 1 alt)" 36.028.0
  nitfixctl set volume-key-steps '{"step":"quarter"}'
  check "Quarter: up and down move by 1/64" same "$(after 32 0)$(after 32 1)" 33.031.0
  check "Quarter: Option gives the full step both ways" same "$(after 32 0 alt)$(after 32 1 alt)" 36.028.0
  check "It stops at the top and the bottom" same "$(after 64 0)$(after 0 1)" 64.00.0
  nitfixctl disable volume-key-steps
  check "Once off, a press is a full step again" same "$(after 32 0)$(after 32 1)" 36.028.0
  "$UI" volume "$(cat "$OUT/volume-before.txt")"
  finish
fi

# Prints a result but claims no row: whether Caps Lock then really engages at once needs a keyboard.
if wants caps-lock-setting; then
  begin caps-lock-delay
  delay() { hidutil property --get CapsLockDelayOverride | awk 'NR > 1 { print $3 }' | sort -u | tr '\n' ' '; }
  forget() { hidutil property --set '{"CapsLockDelayOverride":250}' >/dev/null; }
  load_stand_in
  echo "before: $(delay)"
  nitfixctl enable caps-lock-delay; sleep 0.5; echo "enabled: $(delay)"
  check "Enabling set the delay to 0" grep -qw 0 <<<"$(delay)"
  forget; sleep 0.3; echo "set back from outside: $(delay)"
  check "Another program set it back" grep -q 250 <<<"$(delay)"
  echo wake >$TOUCH; sleep 1; echo "after wake: $(delay)"
  check "After the wake notice it was 0 again" grep -qw 0 <<<"$(delay)"
  forget; echo "set back before the relaunch: $(delay)"; pkill -x nitfix; within 5 not pgrep -xq nitfix; open /Applications/Nitfix.app; within 15 nitfixctl ping >/dev/null; sleep 1
  check "After a relaunch it was 0 again" grep -qw 0 <<<"$(delay)"
  load_stand_in; nitfixctl disable caps-lock-delay; forget; echo wake >$TOUCH; sleep 1
  check "Once off, nothing set it" grep -q 250 <<<"$(delay)"
  nitfixctl enable caps-lock-delay; sleep 0.5; nitfixctl disable caps-lock-delay; sleep 0.5
  check "Turning it off alone left 0 until a restart" grep -qw 0 <<<"$(delay)"
  [ -z "$problem" ] && echo "PASS caps-lock-setting  $seen" || { echo "FAIL caps-lock-setting  $problem"; failed=1; }
fi
# Run after caps-lock-setting and a restart of the guest.
if [[ " $ONLY " == *" caps-lock-restarted "* ]]; then
  delay=$(hidutil property --get CapsLockDelayOverride | awk 'NR > 1 { print $3 }' | sort -u | tr '\n' ' ')
  echo "guest up since $(sysctl -n kern.boottime | sed 's/.*} //'), now $(date), delay: $delay"
  [ "$delay" = "(null) " ] && echo "PASS caps-lock-restarted" || { echo "FAIL caps-lock-restarted"; failed=1; }
fi
exit $failed
