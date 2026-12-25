#!/bin/bash
# Dock click and activation.
. "$(dirname "$0")/lib.sh"
dock() { osascript -e 'tell application "System Events" to tell process "Dock" to tell (first UI element of list 1 whose name is "Finder") to get {(item 1 of (get position)) + (item 1 of (get size)) div 2, (item 2 of (get position)) + (item 2 of (get size)) div 2}' | tr -d ,; }
hidden=$(osascript -e 'tell application "System Events" to get autohide of dock preferences')
osascript -e 'tell application "System Events" to set autohide of dock preferences to false'; sleep 1.5
trap 'osascript -e "tell application \"System Events\" to set autohide of dock preferences to $hidden"' EXIT
echo "INFO Dock was hidden: $hidden"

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
