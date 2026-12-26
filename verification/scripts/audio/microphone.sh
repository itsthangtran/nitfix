# toggle-mic-mute. The virtual BlackHole input is the microphone.
. /tmp/nitfix/scripts/media/lib.sh
loopback_on
T=toggle-mic-mute; item="Mute the microphone"; hotkey $T k; echo "  input $(drive input)"
mic_is() { [ "$(drive input-muted)" = "$1" ]; }
shows() { axdump nitfix 3 | grep -q "$1"; }
checked() { tray | python3 -c 'import json, sys
def rows(all): return [row for one in all for row in [one, *rows(one.get("children", []))]]
sys.exit(not any(row["title"] == sys.argv[1] and row.get("checked") for row in rows(json.load(sys.stdin))))' "$item"; }
unchecked() { ! checked; }

check $T "the microphone starts on" mic_is 0; check $T "no check mark" unchecked
tray "$item" >/dev/null; check $T "the menu item mutes it" until_true 5 mic_is 1
check $T "a message says so" until_true 3 shows "Microphone muted"; shot mic-muted; check $T "check mark" checked
tray "$item" >/dev/null; check $T "the menu item turns it on" until_true 5 mic_is 0
check $T "a message says so too" until_true 3 shows "Microphone on"; shot mic-on; check $T "no check mark again" unchecked
press 40; check $T "the shortcut mutes" until_true 5 mic_is 1; press 40; check $T "and turns it on" until_true 5 mic_is 0

drive mute-changes 5 >/tmp/changes & watcher=$!
sleep 0.5; for n in 1 2 3 4 5; do press 40; done; wait $watcher; echo "    states $(cat /tmp/changes)"
check $T "five quick presses end muted" mic_is 1
pkill -9 -x nitfix; sleep 1; open -a Nitfix; until_true 15 eval 'nitfixctl ping >/dev/null 2>&1'; sleep 2
check $T "a mute by hand stays after a crash" mic_is 1; check $T "and the menu shows it" checked
tray "$item" >/dev/null; check $T "it can be undone there" until_true 5 mic_is 0
nitfixctl hotkey $T none; verdict $T
loopback_off; log_tail; exit $FAILED
