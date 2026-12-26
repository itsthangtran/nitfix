# Rows that need an input device: cycle-audio-input, toggle-mic-mute, sound-menu-inputs.
. /tmp/nitfix/scripts/media/lib.sh
# The golden VM pins this permission to an older build, and macOS then holds back sound to a device that also has inputs.
grant Microphone
loopback_on 2ch 16ch; hole=$(device "BlackHole 2ch"); other_hole=$(device "BlackHole 16ch"); echo "  input $(drive input)"; state() { drive input-muted | cut -d' ' -f1; }
input_is() { [ "$(drive input)" = "$1" ]; }; mic_is() { [ "$(state)" = "$1" ]; }

C=cycle-audio-input; first=$(drive input); [ "$first" = "BlackHole 2ch" ] && other="BlackHole 16ch" || other="BlackHole 2ch"
hotkey $C i; press 34; check $C "the hotkey selects the next input" until_true 5 input_is "$other"; sleep 0.3; shot cycle-input
press 34; check $C "and wraps around" until_true 5 input_is "$first"; check $C "returns the name" eq "$(nitfixctl run $C)" "$other"
until_true 5 input_is "$other"; press 34; until_true 5 input_is "$first"; nitfixctl hotkey $C none; verdict $C

T=toggle-mic-mute; hotkey $T k; icon() { axdump nitfix 3 | grep -q "$1"; }; no_icon() { ! icon "Microphone"; }
check $T "no icon before" no_icon
nitfixctl enable $T; nitfixctl set $T '{"menu-bar-icon":"always","sound-effects":true,"indicator":true}'
check $T "the icon says the microphone is on" until_true 5 icon "Microphone is on"
# Listen on the device that is not the microphone: muting an input also silences what its own loopback hands out.
echo "  input $(drive input)"; drive set-output "$other_hole"; osascript -e 'set volume output volume 100 without output muted'
level=$(drive hear "$other_hole"); check $T "nothing plays before" eq "$level" 0.0000
(sleep 0.7; press 40) & level=$(drive hear "$other_hole"); wait $!
check $T "the hotkey mutes" until_true 5 mic_is 1; echo "    level $level"; check $T "with a sound" awk "BEGIN {exit !(\"$level\" + 0 > 0)}"; check $T "the icon follows" until_true 5 icon "Microphone is muted"
press 40; check $T "again unmutes" until_true 5 mic_is 0; sleep 2; press 40; until_true 5 icon "Microphone is muted"; shot mic-muted; check $T "reports the state" eq "$(nitfixctl run $T --args '{"state":"get"}')" on
click_on nitfix "Microphone is muted"; check $T "a click on the icon unmutes" until_true 5 mic_is 0
nitfixctl set $T '{"menu-bar-icon":"muted"}'; check $T "only while muted: no icon" until_true 5 no_icon; press 40; check $T "only while muted: icon" until_true 5 icon "Microphone is muted"; press 40; until_true 5 mic_is 0
nitfixctl disable $T; check $T "off: the icon is gone" until_true 5 no_icon; nitfixctl hotkey $T none; verdict $T

S=sound-menu-inputs; defaults -currentHost write com.apple.controlcenter Sound -int 18; sleep 2
menu() { axdump ControlCenter 7; }; inputs() { menu | grep -q 'AXHeading||Input'; }; none() { ! inputs; }; open_menu() { click_on MenuBarAgent menuextra.sound "${1:-click}"; sleep 1.3; }
shut() { drive key 53; sleep 0.8; }
open_menu; check $S "off: only outputs" none; shut; open_menu optclick; check $S "off: Option-click lists inputs" inputs; shut
nitfixctl enable $S; sleep 3; open_menu; check $S "on: a plain click lists inputs" inputs; shot sound-menu-inputs; menu | grep 'AXHeading\|sound-device'
click_on ControlCenter "sound-device-BlackHole 16ch"; sleep 1; shut; open_menu; check $S "on: it works again" inputs
open_menu; check $S "on: a second click closes it" none; sleep 0.5; echo "  Option is up: $(osascript -l JavaScript -e 'ObjC.import("AppKit"); $.NSEvent.modifierFlags & 0x80000')"
nitfixctl disable $S; open_menu; check $S "off again: only outputs" none; shut; defaults -currentHost delete com.apple.controlcenter Sound; verdict $S

loopback_off
log show --last 4m --predicate 'process == "nitfix" AND subsystem CONTAINS "nitfix"' --style compact | tail -8
