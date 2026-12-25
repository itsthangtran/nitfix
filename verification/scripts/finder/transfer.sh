#!/bin/bash
# Move, copy, spacers, sidebar tab, and column fit.
. "$(dirname "$0")/lib.sh"
LONG='a much longer file name that needs a wide column.txt'

for s in move-selection-to copy-selection-to; do
  fresh; echo old >"$W/sub/a.txt"; mkdir -p "$W/Pack.app/Contents"; window "$W"; pick "$W/a.txt" "$W/Pack.app"
  nitfixctl run $s --args "{\"destination\":\"$W/sub\"}"; sleep 1.5; echo "INFO $(files "$W/sub")"
  is $s "nothing replaced" old "$(cat "$W/sub/a.txt")"; is $s "arrived with a number" a "$(cat "$W/sub/a 2.txt")"; is $s "package whole" yes "$([ -d "$W/sub/Pack.app/Contents" ] && echo yes)"
  want=yes; [ $s = move-selection-to ] && want=no; is $s "original" $want "$([ -e "$W/a.txt" ] && echo yes || echo no)"
done
s=move-selection-to; fresh; on $s; window "$W"; pick "$W/b.txt"; WAIT=2 key 46 cs; shot move-picker
osascript -e 'tell application "System Events" to keystroke "g" using {command down, shift down}'; sleep 1
osascript -e "tell application \"System Events\" to keystroke \"$W/sub\""; sleep 0.8; key 36; sleep 1; shot move-picker-path; key 36; sleep 1.5
is $s "Shift+Command+M and the picker" "b.txt,deep" "$(files "$W/sub")"; key 53; off $s
s=copy-selection-to; fresh; on $s; window "$W"; pick "$W/b.txt"; WAIT=2 key 46 cso
osascript -e 'tell application "System Events" to keystroke "g" using {command down, shift down}'; sleep 1
osascript -e "tell application \"System Events\" to keystroke \"$W/sub\""; sleep 0.8; key 36; sleep 1; key 36; sleep 1.5
is $s "Option+Shift+Command+M and the picker" "b.txt,deep yes" "$(files "$W/sub") $([ -e "$W/b.txt" ] && echo yes)"; key 53; off $s

s=finder-sidebar-spacers
place() { osascript -e 'tell application "System Events" to tell process "Finder" to set r to (first row of outline 1 of scroll area 1 of splitter group 1 of window 1 whose value of static text 1 of UI element 1 is "'"$1"'")' -e 'tell application "System Events" to get {(item 1 of (get position of r)) + 50, item 2 of (get position of r)}' 2>&1 | tr -d ,; }
sidebar() { osascript -e 'tell application "System Events" to tell process "Finder" to get value of static text 1 of UI element 1 of rows of outline 1 of scroll area 1 of splitter group 1 of window 1' 2>&1; }
blank=$'\xc2\xa0'
unspace() { local at; for _ in 1 2 3; do at=$(place "$blank"); [[ $at =~ ^[0-9]+\ [0-9]+$ ]] || return; set -- $at; ui context com.apple.finder "$1" $(($2 + 12)) none "Remove from Sidebar" >/dev/null; sleep 1; done; }
window "$W"; unspace
nitfixctl run $s; sleep 1.5; shot spacer; nitfixctl run $s; sleep 1.5; is $s "a second spacer is shown and selected" "Sidebar Spacers 1" "$(basename "$(folder)") $(finder "count (selection as alias list)")"; is $s "spacers have invisible names" 0 "$(ls "$HOME/Library/Application Support/Nitfix/Sidebar Spacers" | LC_ALL=C grep -c "[!-~]")"
window "$HOME/Library/Application Support/Nitfix/Sidebar Spacers" "list view"; is $s "no spacer in the sidebar yet" 0 "$(sidebar | grep -c "Applications, $blank, Desktop")"
set -- $(place Desktop); input drop 241 155 100 "$2"; sleep 1.5; is $s "dragged between Applications and Desktop, it stays there" 1 "$(sidebar | grep -c "Applications, $blank, Desktop")"; shot spacer-in-sidebar
unspace; is $s "removed from the sidebar again" 0 "$(sidebar | grep -c "Applications, $blank, Desktop")"

s=fit-columns-now
fresh; on $s; window "$W" "column view"
width() { osascript -e 'tell application "System Events" to tell process "Finder" to get value of attribute "AXSize" of (last scroll area of scroll area 1 of (first UI element of splitter group 1 of splitter group 1 of window 1 whose role is "AXBrowser"))' 2>&1 | cut -d, -f1; }
a=$(width); shot fit-before; WAIT=1.5 key 0 t; b=$(width); shot fit-after; echo "INFO width $a -> $b"
is $s "Control+A widens the column" yes "$([ "$b" -gt "$a" ] 2>/dev/null && echo yes)"
on auto-column-width; sleep 4; window "$W" "column view"; sleep 1
is $s "while automatic fitting is on, it says so and does nothing" 1 "$(nitfixctl run $s 2>&1 | grep -c "Finder already fits columns automatically")"
off auto-column-width; sleep 4; window "$W" "column view"; a=$(width); WAIT=1.5 key 0 t
is $s "automatic fitting off: Control+A widens the column again" yes "$([ "$(width)" -gt "$a" ] 2>/dev/null && echo yes)"; off $s

s=sidebar-middle-click-tab
fresh; window "$W"; on $s
row() { osascript -e 'tell application "System Events" to tell process "Finder" to set r to (first row of outline 1 of scroll area 1 of splitter group 1 of window 1 whose value of static text 1 of UI element 1 is "'"$1"'")' -e 'tell application "System Events" to get {(item 1 of (get position of r)) + 50, (item 2 of (get position of r)) + 10}' 2>&1 | tr -d ,; }
at=$(row Applications); echo "INFO row $at"; shot sidebar
input click $at 2; sleep 1.5; is $s "new tab with the folder" "2 /Applications/" "$(windows) $(folder)"; shot sidebar-tab
off $s; window "$W"; input click $at 2; sleep 1; is $s "off: no tab" 1 "$(windows)"

finish
