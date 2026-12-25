#!/bin/bash
# Cut and paste, Return, Escape, Delete.
. "$(dirname "$0")/lib.sh"
LONG='a much longer file name that needs a wide column.txt'

s=finder-cut-paste
fresh; window "$W"; pick "$W/a.txt"
key 7 c; go "$W/sub"; key 9 c; sleep 1
is $s "off: Command+X does nothing" "$LONG,a.txt,b.txt,sub" "$(files "$W")"
fresh; on $s; window "$W"; pick "$W/a.txt"
key 7 c; is $s "cut leaves the file in place" "$LONG,a.txt,b.txt,sub" "$(files "$W")"
go "$W/sub"; key 9 c; sleep 1.2
is $s "paste moves it" "a.txt,deep" "$(files "$W/sub")"
is $s "source is gone" "$LONG,b.txt,sub" "$(files "$W")"
key 6 c; sleep 1.2; is $s "undo moves it back" "$LONG,a.txt,b.txt,sub" "$(files "$W")"
go "$W"; pick "$W/a.txt"; key 7 c; pick "$W/b.txt"; key 8 c; go "$W/sub"; key 9 c; sleep 1.2
is $s "a copy after the cut pastes a copy" "b.txt,deep|$LONG,a.txt,b.txt,sub" "$(files "$W/sub")|$(files "$W")"
go "$W"; pick "$W/a.txt"; key 36; is $s "renaming started" AXTextField "$(focus)"
key 0 c; key 7 c; is $s "Command+X cuts text while renaming" yes "$(same a.txt "$(pbpaste)")"
key 53
off $s; is $s "off again: Command+X ignored" 0 "$(pick "$W/b.txt"; before=$(osascript -e 'clipboard info' | wc -c); key 7 c; [ "$before" = "$(osascript -e 'clipboard info' | wc -c)" ]; echo $?)"

s=open-with-return
fresh; window "$W"; pick "$W/sub"; key 36
is $s "off: Return renames" AXTextField "$(focus)"; key 53
on $s; pick "$W/sub"; key 36; sleep 0.5; is $s "Return opens the folder" "$W/sub/" "$(folder)"
go "$W"; pick "$W/b.txt"; key 36 s; is $s "Shift+Return renames" AXTextField "$(focus)"
osascript -e 'tell application "System Events" to keystroke "renamed"'; sleep 0.3; key 36; sleep 0.5
is $s "Return ends the rename" "yes" "$([ -e "$W/renamed.txt" ] && echo yes)"
is $s "and opens nothing" "com.apple.finder $W/" "$(front) $(folder)"
pick "$W/a.txt"; key 120; is $s "F2 renames" AXTextField "$(focus)"; key 53
off $s; pick "$W/sub"; key 36; is $s "off again: Return renames" AXTextField "$(focus)"; key 53

s=escape-to-parent
fresh; window "$W/sub/deep"; key 53; is $s "off: Escape stays" "$W/sub/deep/" "$(folder)"
on $s; key 53; is $s "Escape goes up" "$W/sub/" "$(folder)"
go "$W"; pick "$W/a.txt"; key 36; key 53; is $s "ends a rename first" "AXOutline $W/" "$(focus) $(folder)"
pick "$W/a.txt"; WAIT=1.5 key 49
ql() { osascript -e 'tell application "System Events" to tell process "Finder" to count (windows whose subrole is "Quick Look")'; }
is $s "Quick Look is open" 1 "$(ql)"; shot escape-quicklook
WAIT=1.2 key 53; is $s "closes Quick Look first" "0 $W/" "$(ql) $(folder)"
WAIT=1.2 key 3 c; is $s "search field has the keyboard" AXTextField "$(focus)"
osascript -e 'tell application "System Events" to keystroke "zzz"'; sleep 1; shot escape-search
WAIT=1.2 key 53; WAIT=1.2 key 53; echo "INFO search ended at: $(folder)"
off $s; window "$W/sub"; key 53; is $s "off again: Escape stays" "$W/sub/" "$(folder)"

s=delete-key-trash
fresh; window "$W"; pick "$W/a.txt"; key 51; is $s "off: Delete does nothing" yes "$([ -e "$W/a.txt" ] && echo yes)"
on $s; pick "$W/a.txt"; key 51; sleep 0.8
is $s "Delete trashes" "gone" "$([ -e "$W/a.txt" ] || echo gone)"; is $s "it is in the Trash" yes "$([ -e "$HOME/.Trash/a.txt" ] && echo yes)"
pick "$W/b.txt"; key 36; key 51; key 53; is $s "Delete edits a name while renaming" yes "$([ -e "$W/b.txt" ] && echo yes)"
echo d >"$HOME/Desktop/nitfix-desk.txt"; finder 'close every Finder window' >/dev/null; sleep 1; pick "$HOME/Desktop/nitfix-desk.txt"; sleep 0.5; key 51; sleep 0.8
is $s "works on the desktop" gone "$([ -e "$HOME/Desktop/nitfix-desk.txt" ] || echo gone)"
nitfixctl enable delete-key-back; sleep 0.5
is $s "Delete goes back refuses to share the key" 1 "$(nitfixctl list | grep delete-key-back | grep -c "Turn off")"; nitfixctl disable delete-key-back
off $s; window "$W"; pick "$W/b.txt"; key 51; is $s "off again: Delete ignored" yes "$([ -e "$W/b.txt" ] && echo yes)"
rm -f "$HOME/.Trash/a.txt" "$HOME/.Trash/nitfix-desk.txt" "$HOME/Desktop/nitfix-desk.txt"

s=delete-key-back
fresh; window "$W"; pick "$W/sub"; key 31 c; is $s "in the subfolder" "$W/sub/" "$(folder)"
key 51; is $s "off: Delete stays" "$W/sub/" "$(folder)"
on $s; WAIT=2 key 51; is $s "Delete goes back" "$W/" "$(folder)"; is $s "the folder left is selected" sub "$(picked)"
key 51 s; is $s "Shift+Delete goes forward" "$W/sub/" "$(folder)"
off $s; key 51; is $s "off again: Delete stays" "$W/sub/" "$(folder)"
finish
