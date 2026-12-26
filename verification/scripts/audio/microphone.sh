# toggle-mic-mute. BlackHole 2ch is the microphone, and BlackHole 16ch the output that is listened to:
# muting an input also silences what its own loopback hands out.
. /tmp/nitfix/scripts/media/lib.sh
# The golden VM pins this permission to an older build, and macOS then holds back sound to a device that also has inputs.
grant Microphone
loopback_on 2ch 16ch; ear=$(device "BlackHole 16ch"); drive set-output "$ear" >/dev/null; osascript -e 'set volume output volume 100 without output muted'
T=toggle-mic-mute; hotkey $T k; echo "  input $(drive input)"
mic_is() { [ "$(drive input-muted | cut -d' ' -f1)" = "$1" ]; }
shows() { axdump nitfix 3 | grep -q "$1"; }
hides() { ! shows "$1"; }
ask() { nitfixctl run $T --args "{\"state\":\"$1\"}"; }
loud() { awk "BEGIN {exit !(\"$1\" + 0 > 0)}"; }
press_and_hear() { (sleep 0.7; press 40) & level=$(drive hear "$ear"); wait $!; echo "    level $level"; }

check $T "no icon before" hides "Microphone is"
nitfixctl enable $T; nitfixctl set $T '{"menu-bar-icon":"always","sound-effects":true,"indicator":true}'
check $T "the icon says the microphone is on" until_true 5 shows "Microphone is on"
check $T "nothing plays before" eq "$(drive hear "$ear")" 0.0000
press_and_hear; check $T "the hotkey mutes the input" mic_is 1; check $T "muting plays a sound" loud "$level"
check $T "the icon follows" until_true 3 shows "Microphone is muted"
sleep 2; press_and_hear; check $T "again unmutes" mic_is 0; check $T "unmuting plays a sound" loud "$level"; sleep 2
press 40; check $T "a message says it is muted" until_true 3 shows "Microphone muted"; shot mic-muted; sleep 3
press 40; check $T "a message says it is on" until_true 3 shows "Microphone on"; shot mic-on; sleep 3

# The sound keeps the first change busy, so the requests in between have to wait.
drive mute-changes 6 >/tmp/changes & watcher=$!
sleep 0.5; for state in on off on off on off; do ask $state >/dev/null; sleep 0.05; done; wait $watcher
check $T "six quick requests change the input twice, to the last one" eq "$(cat /tmp/changes)" "0 1 0"

nitfixctl set $T '{"menu-bar-icon":"muted","sound-effects":false,"indicator":false}'
check $T "icon only while muted: none" until_true 5 hides "Microphone is"
press_and_hear; check $T "sound off: silent" eq "$level" 0.0000; check $T "message off: none" hides "Microphone muted"
check $T "icon only while muted: there" shows "Microphone is muted"; check $T "reports the state" eq "$(ask get)" on
click_on nitfix "Microphone is muted"; check $T "a click on the icon unmutes" until_true 5 mic_is 0
tray | grep -i micro; tray "Toggle microphone mute"; check $T "the menu item mutes" until_true 5 mic_is 1
sleep 0.5; tray "Toggle microphone mute"; check $T "and unmutes" until_true 5 mic_is 0
nitfixctl disable $T; nitfixctl hotkey $T none; press 40; sleep 1; check $T "off: the hotkey does nothing" mic_is 0; verdict $T
loopback_off
log show --last 4m --predicate 'process == "nitfix" AND subsystem CONTAINS "nitfix"' --style compact | tail -8
