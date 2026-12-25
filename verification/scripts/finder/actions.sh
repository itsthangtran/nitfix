#!/bin/bash
# New file, paste, selection, tabs, windows, Finder toggle and hidden files.
. "$(dirname "$0")/lib.sh"
LONG='a much longer file name that needs a wide column.txt'
tabs() { finder 'count Finder windows'; }

s=option-n-new-file
fresh; window "$W/sub"; key 45 o; is $s "off: no file" deep "$(files "$W/sub")"
on $s; WAIT=1.5 key 45 o; is $s "file made and being renamed" "1 AXTextField" "$(ls "$W/sub" | grep -c txt) $(focus)"; shot new-file
osascript -e 'tell application "System Events" to keystroke "note"'; sleep 0.3; key 36; sleep 0.5; is $s "typed name is used" "deep,note.txt" "$(files "$W/sub")"
WAIT=1.5 key 45 o; key 53; WAIT=1.5 key 45 o; key 53; echo "INFO $(files "$W/sub")"; is $s "names are numbered" 3 "$(ls "$W/sub" | grep -c txt)"
nitfixctl set $s '{"extension":"md"}'; sleep 0.5; WAIT=1.5 key 45 o; key 53; is $s "extension option" 1 "$(ls "$W/sub" | grep -c '\.md$')"
off $s; key 45 o; is $s "off again: no file" 4 "$(ls "$W/sub" | grep -vc deep)"

s=paste-as-file
fresh; window "$W/sub"; printf 'hello there' | pbcopy; key 9 c; is $s "off: no text file" 0 "$(ls "$W/sub" | grep -c "[.]txt")"; rm -f "$W"/sub/*.textClipping
on $s; WAIT=1.5 key 9 c; echo "INFO $(files "$W/sub")"; is $s "text becomes a file" yes "$(same "hello there" "$(cat "$W/sub/"*.txt)")"
screencapture -x -R0,0,50,50 "$W/p.png"; osascript -e "set the clipboard to (read (POSIX file \"$W/p.png\") as «class PNGf»)"; WAIT=2 key 9 c
is $s "image becomes a PNG" "PNG image data" "$(file -b "$W/sub/"*.png | cut -d, -f1)"
nitfixctl set $s '{"image-format":"jpeg"}'; sleep 0.5; WAIT=2 key 9 c; is $s "JPEG option" "JPEG image data" "$(file -b "$W/sub/"*.jp*g | cut -d, -f1)"
go "$W"; pick "$W/a.txt"; key 8 c; go "$W/sub"; WAIT=1.5 key 9 c; is $s "copied files paste natively" yes "$(same a "$(cat "$W/sub/a.txt")")"
off $s; n=$(ls "$W/sub" | grep -c "[.]txt"); printf x | pbcopy; key 9 c; is $s "off again: no text file" "$n" "$(ls "$W/sub" | grep -c "[.]txt")"

s=invert-finder-selection
fresh; on $s
for v in list icon column; do window "$W" "$v view"; pick "$W/a.txt"; WAIT=1 key 34 t; is $s "$v view" "$LONG,b.txt,sub" "$(picked)"; done
off $s; pick "$W/a.txt"; key 34 t; is $s "off: not inverted" no "$([ "$(picked)" = "$LONG,b.txt,sub" ] && echo yes || echo no)"

s=reopen-closed-tab
fresh; window "$W"; on $s; key 17 c; go "$W/sub"; key 17 c; go "$W/sub/deep"; is $s "three tabs" 3 "$(tabs)"
key 13 c; key 13 c; is $s "two closed" 1 "$(tabs)"; WAIT=1.5 key 17 cs; is $s "first back" "2 $W/sub/" "$(tabs) $(folder)"
WAIT=1.5 key 17 cs; is $s "second back" "3 $W/sub/deep/" "$(tabs) $(folder)"; shot reopened
key 13 c; off $s; WAIT=1 key 17 cs; is $s "off: nothing reopens" 2 "$(tabs)"

s=command-q-closes-finder
fresh; on $s; open -a TextEdit; sleep 1.5; window "$W"; p=$(pgrep -x Finder); WAIT=1.5 key 12 c
is $s "windows closed, previous app back, Finder alive" "0 com.apple.TextEdit $p" "$(windows) $(front) $(pgrep -x Finder)"
open -a TextEdit; sleep 1; window "$W"; open -a TextEdit; sleep 1.5; input hold +55 300 +48 -48 600 +12 -12 600 -55; sleep 1.5
is $s "Q on Finder in the app switcher closes its windows" "0 $p" "$(windows) $(pgrep -x Finder)"
off $s; window "$W"; WAIT=1.5 key 12 c; is $s "off: Command+Q does nothing" "1 com.apple.finder" "$(windows) $(front)"; killall TextEdit

s=toggle-finder
nitfixctl enable $s; nitfixctl hotkey $s ctrl+opt+cmd+f; fresh
visible() { osascript -e 'tell application "System Events" to get visible of process "Finder"'; }
for others in "another app open" "no other app open"; do
  if [ "$others" = "another app open" ]; then open -a TextEdit; else killall TextEdit; fi; sleep 1.5; window "$W"
  WAIT=1.5 key 3 cot; is $s "$others: hotkey hides Finder" false "$(visible)"
  WAIT=1.5 key 3 cot; is $s "$others: hotkey shows it" "true com.apple.finder 1" "$(visible) $(front) $(windows)"
done
finder 'close every Finder window' >/dev/null; open -a TextEdit; sleep 1.5; is $s "another app is in front and Finder has no window" "com.apple.TextEdit 0" "$(front) $(windows)"
WAIT=2 key 3 cot; is $s "without a window, the hotkey opens one" "com.apple.finder 1" "$(front) $(windows)"; shot toggle-finder-opened; killall TextEdit
nitfixctl hotkey $s none; nitfixctl disable $s

s=show-hidden-files
value() { defaults read com.apple.finder AppleShowAllFiles 2>/dev/null || echo unset; }
before=$(value); on $s; sleep 4; is $s "preference on" 1 "$(value)"; touch "$W/.hidden"; window "$W"; sleep 1; shot hidden-files
off $s; sleep 4; is $s "earlier value back" "$before" "$(value)"

finish
