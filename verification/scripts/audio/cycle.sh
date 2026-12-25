# cycle-audio-output with a second output device.
. /tmp/nitfix/scripts/media/lib.sh
C=cycle-audio-output; first=$(drive output); read -r code id <<<"$(drive second-output)"; echo "  made $code $id"; sleep 1
hotkey $C o; press 31; sleep 1; check $C "the hotkey selects the next output" eq "$(drive output)" "Second Output"; shot cycle-output
press 31; sleep 1; check $C "and wraps around" eq "$(drive output)" "$first"
check $C "returns the name" eq "$(nitfixctl run $C)" "Second Output"; press 31; sleep 1
drive remove-output "$id"; sleep 1; check $C "one device stays selected" eq "$(nitfixctl run $C)" "$first"; nitfixctl hotkey $C none; verdict $C
