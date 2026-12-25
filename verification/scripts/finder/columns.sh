#!/bin/bash
# Automatic column width, compared with the width that fitting the columns by hand gives.
. "$(dirname "$0")/lib.sh"
s=auto-column-width
second() { osascript -e 'tell application "System Events" to tell process "Finder" to get item 1 of (get size of scroll area 2 of scroll area 1 of (first UI element of splitter group 1 of splitter group 1 of window 1 whose role is "AXBrowser"))' 2>&1; }
value() { defaults read com.apple.finder _FXEnableColumnAutoSizing 2>/dev/null || echo unset; }
before=$(value); fresh; window "$W" "column view"; plain=$(second)
nitfixctl enable fit-columns-now; sleep 0.5; WAIT=1.5 key 0 t; fitted=$(second); nitfixctl disable fit-columns-now
. "$HERE/../lib/without-accessibility.sh"; trap "accessibility on" EXIT; accessibility off
is $s "Nitfix runs without Accessibility" no "$([ "$ACCESSIBILITY" = granted ] && echo yes || echo no)"
is $s "the test name needs more than the standard width" yes "$([ "$fitted" -gt "$plain" ] && echo yes)"
on $s; sleep 4
for i in 1 2 3 4 5; do
  window "$W" "column view"; early=$(second); sleep 1.5
  is $s "new window $i fits the longest name" "$fitted" "$(second)"; [ "$early" = "$fitted" ] || echo "INFO window $i first had $early"
done
shot auto-columns
pick "$W/sub"; key 124; is $s "still fits after opening a folder" "$fitted" "$(second)"; shot auto-columns-browsed
off $s; sleep 4; window "$W" "column view"
is $s "off: standard width" "$plain" "$(second)"; is $s "off: earlier preference back" "$before" "$(value)"
finish
