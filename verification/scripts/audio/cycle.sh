# cycle-audio-output with a second output device.
. /tmp/nitfix/scripts/media/lib.sh
C=cycle-audio-output; first="Apple Virtual Sound Device"
real() { drive outputs | awk '/Apple Virtual/{print $1}'; }
clean() { drive set-output "$(real)" >/dev/null; for id in $(drive outputs | awk '/Second/{print $1}'); do drive remove-output "$id" >/dev/null; done; ! drive outputs | grep -q Second; }
is() { [ "$(drive output)" = "$1" ]; }
until_true 10 clean || echo "  a second output is left over"
read -r code id <<<"$(drive second-output)"; echo "  made $code $id"; drive outputs
hotkey $C o; press 31; check $C "the hotkey selects the next output" until_true 5 is "Second Output"; sleep 0.3; shot cycle-output
press 31; check $C "and wraps around" until_true 5 is "$first"
check $C "returns the name" eq "$(nitfixctl run $C)" "Second Output"; until_true 5 is "Second Output"
until_true 10 clean; check $C "one device stays selected" eq "$(nitfixctl run $C)" "$first"
read -r code id <<<"$(drive second-output)"; tray "Next sound output" >/dev/null; check $C "the menu item selects the next output" until_true 5 is "Second Output"
quit_nitfix; check $C "quit: the choice stays" is "Second Output"; start_nitfix
nitfixctl disable $C; press 31; sleep 1.5; check $C "off: the shortcut does nothing" is "Second Output"; check $C "off: not in the menu" eq "$(tray | grep -c "Next sound output")" 0
until_true 10 clean; verdict $C; log_tail; exit $FAILED
