#!/bin/bash
# Move, copy, spacers, sidebar tab, column fit, Dock click and activation.
. "$(dirname "$0")/lib.sh"
LONG='a much longer file name that needs a wide column.txt'
dock() { osascript -e 'tell application "System Events" to tell process "Dock" to tell (first UI element of list 1 whose name is "Finder") to get {(item 1 of (get position)) + (item 1 of (get size)) div 2, (item 2 of (get position)) + (item 2 of (get size)) div 2}' | tr -d ,; }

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
nitfixctl run $s; sleep 1.5; shot spacer; nitfixctl run $s; sleep 1.5; is $s "a second spacer is shown and selected" "Sidebar Spacers 1" "$(basename "$(folder)") $(finder "count (selection as alias list)")"; is $s "spacers have invisible names" 0 "$(ls "$HOME/Library/Application Support/Nitfix/Sidebar Spacers" | LC_ALL=C grep -c "[!-~]")"

s=fit-columns-now
fresh; on $s; window "$W" "column view"
width() { osascript -e 'tell application "System Events" to tell process "Finder" to get value of attribute "AXSize" of (last scroll area of scroll area 1 of (first UI element of splitter group 1 of splitter group 1 of window 1 whose role is "AXBrowser"))' 2>&1 | cut -d, -f1; }
a=$(width); shot fit-before; WAIT=1.5 key 0 t; b=$(width); shot fit-after; echo "INFO width $a -> $b"
is $s "Control+A widens the column" yes "$([ "$b" -gt "$a" ] 2>/dev/null && echo yes)"; off $s

s=sidebar-middle-click-tab
fresh; window "$W"; on $s
row() { osascript -e 'tell application "System Events" to tell process "Finder" to set r to (first row of outline 1 of scroll area 1 of splitter group 1 of window 1 whose value of static text 1 of UI element 1 is "'"$1"'")' -e 'tell application "System Events" to get {(item 1 of (get position of r)) + 50, (item 2 of (get position of r)) + 10}' 2>&1 | tr -d ,; }
at=$(row Applications); echo "INFO row $at"; shot sidebar
input click $at 2; sleep 1.5; is $s "new tab with the folder" "2 /Applications/" "$(windows) $(folder)"; shot sidebar-tab
off $s; window "$W"; input click $at 2; sleep 1; is $s "off: no tab" 1 "$(windows)"

s=finder-dock-click
at=$(dock); echo "INFO dock $at"; fresh; on $s; window "$W"; input click $at; sleep 1.5; is $s "focused: a click opens a window" 2 "$(windows)"
open -a TextEdit; sleep 1.5; input click $at; sleep 1.5; is $s "from another app it only switches" "com.apple.finder 2" "$(front) $(windows)"
nitfixctl set $s '{"click":"always-new"}'; sleep 0.5; open -a TextEdit; sleep 1; input click $at; sleep 1.5; is $s "always-new" 3 "$(windows)"
nitfixctl set $s '{"click":"app","app":"com.apple.TextEdit"}'; sleep 0.5; input click $at; sleep 1.5; is $s "opens another app" "com.apple.TextEdit 3" "$(front) $(windows)"
off $s; input click $at; sleep 1.5; is $s "off: plain switch" "com.apple.finder 3" "$(front) $(windows)"

s=finder-new-window-on-activate
finder 'close every Finder window' >/dev/null; open -a TextEdit; sleep 1.5; on $s
input hold +55 200 +48 -48 400 -55; sleep 2; is $s "Command+Tab to Finder opens a window" "com.apple.finder 1" "$(front) $(windows)"
off $s; finder 'close every Finder window' >/dev/null; open -a TextEdit; sleep 1.5; input hold +55 200 +48 -48 400 -55; sleep 2
is $s "off: none opens" "com.apple.finder 0" "$(front) $(windows)"; killall TextEdit
finish
