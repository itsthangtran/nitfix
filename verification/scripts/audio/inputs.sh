# Rows that need an input device: cycle-audio-input, sound-menu-inputs.
. /tmp/nitfix/scripts/media/lib.sh
loopback_on 2ch 16ch; echo "  input $(drive input)"
input_is() { [ "$(drive input)" = "$1" ]; }

C=cycle-audio-input; first=$(drive input); [ "$first" = "BlackHole 2ch" ] && other="BlackHole 16ch" || other="BlackHole 2ch"
hotkey $C i; press 34; check $C "the hotkey selects the next input" until_true 5 input_is "$other"; sleep 0.3; shot cycle-input
press 34; check $C "and wraps around" until_true 5 input_is "$first"; check $C "returns the name" eq "$(nitfixctl run $C)" "$other"
until_true 5 input_is "$other"; press 34; until_true 5 input_is "$first"; nitfixctl hotkey $C none; verdict $C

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
