#!/bin/bash
# Move, copy, spacers, sidebar tab, column fit, Dock click and activation.
. "$(dirname "$0")/lib.sh"
LONG='a much longer file name that needs a wide column.txt'
for s in move-selection-to copy-selection-to; do
  fresh; echo old >"$W/sub/a.txt"; mkdir -p "$W/Pack.app/Contents"; window "$W"; pick "$W/a.txt" "$W/Pack.app"
  nitfixctl run $s --args "{\"destination\":\"$W/sub\"}"; sleep 1.5; echo "INFO $(files "$W/sub")"
  is $s "nothing replaced" old "$(cat "$W/sub/a.txt")"; is $s "arrived with a number" a "$(cat "$W/sub/a 2.txt")"; is $s "package whole" yes "$([ -d "$W/sub/Pack.app/Contents" ] && echo yes)"
  want=yes; [ $s = move-selection-to ] && want=no; is $s "original" $want "$([ -e "$W/a.txt" ] && echo yes || echo no)"
done
s=finder-sidebar-spacers
nitfixctl run $s; sleep 1.5; shot spacer; nitfixctl run $s; sleep 1.5; echo "INFO $(folder) selected=[$(picked)]"
s=show-hidden-files
value() { defaults read com.apple.finder AppleShowAllFiles 2>/dev/null || echo unset; }
before=$(value); on $s; sleep 4; is $s "preference on" 1 "$(value)"; touch "$W/.hidden"; window "$W"; sleep 1; shot hidden-files
off $s; sleep 4; is $s "earlier value back" "$before" "$(value)"

s=auto-column-width
value() { defaults read com.apple.finder _FXEnableColumnAutoSizing 2>/dev/null || echo unset; }
before=$(value); on $s; sleep 4; is $s "preference on" 1 "$(value)"; window "$W" "column view"; sleep 1; shot auto-columns
off $s; sleep 4; is $s "earlier value back" "$before" "$(value)"
finish
