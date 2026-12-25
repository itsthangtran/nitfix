#!/bin/bash
# Cut and paste in ForkLift 4, on the trial of its official download.
. "$(dirname "$0")/lib.sh"
APP=/Applications/ForkLift.app ID=com.binarynights.ForkLift
if [ ! -d $APP ]; then
  curl -sL -m 120 -o /tmp/forklift.zip https://download.binarynights.com/ForkLift/ForkLift4.zip && ditto -xk /tmp/forklift.zip /Applications
fi
spctl -a -vv $APP 2>&1 | grep source; echo "INFO ForkLift $(defaults read $APP/Contents/Info CFBundleShortVersionString)"
LONG='a much longer file name that needs a wide column.txt'
s=finder-cut-paste
show() { open -a $APP "$1"; sleep 2; }
# select <name>: clicks the file in the list.
select_file() {
  local line; line=$(ui dump $ID 16 | grep -v AXMenu | grep -F "value=\"$1\"" | grep -v '\[-\]' | head -1)
  local box; box=$(sed -E 's/.*\[(-?[0-9]+),(-?[0-9]+) ([0-9]+)x([0-9]+)\].*/\1 \2 \3 \4/' <<<"$line"); set -- $box
  [ $# = 4 ] || { is $s "ForkLift: $1 can be clicked" yes no; return 1; }
  input click $(($1 + 10)) $(($2 + $4 / 2)); sleep 0.5
}
killall ForkLift 2>/dev/null; sleep 1; fresh; show "$W"; sleep 6
for button in "Don’t Allow" "Don't Allow"; do ui press UserNotificationCenter "$button" AXButton 2>/dev/null; done; sleep 1; shot forklift
is $s "ForkLift: it is in front" $ID "$(front)"
on $s; show "$W"; select_file a.txt; WAIT=1 key 7 c; shot forklift-cut
is $s "ForkLift: cut leaves the file in place" "$LONG,a.txt,b.txt,sub" "$(files "$W")"
show "$W/sub"; WAIT=2.5 key 9 c; shot forklift-pasted
is $s "ForkLift: paste moves it" "a.txt,deep|$LONG,b.txt,sub" "$(files "$W/sub")|$(files "$W")"
show "$W"; select_file b.txt; WAIT=1 key 8 c; show "$W/sub"; WAIT=2.5 key 9 c
is $s "ForkLift: a copy still pastes a copy" "a.txt,b.txt,deep|$LONG,b.txt,sub" "$(files "$W/sub")|$(files "$W")"
off $s; killall ForkLift; sleep 2; fresh; show "$W"; sleep 5; select_file a.txt; shot forklift-off; WAIT=1 key 7 c; show "$W/sub"; WAIT=2.5 key 9 c
is $s "ForkLift: turned off, the keys move nothing" "$LONG,a.txt,b.txt,sub" "$(files "$W")"
killall ForkLift
finish
