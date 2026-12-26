#!/bin/bash
GROUP=pointer
. "$(dirname "$0")/../input/lib.sh"
middle=$("$UI" screen)

if wants center-pointer; then
  begin center-pointer
  nitfixctl enable center-pointer; nitfixctl hotkey center-pointer cmd+ctrl+alt+9
  "$UI" move 200 300
  check "The pointer started at 200,300" same "$(place)" 200,300
  "$UI" key 25 cmd+ctrl+alt; sleep 0.6
  check "The shortcut moved it to $middle, the middle of the display" same "$(place)" "$middle"
  off center-pointer; "$UI" move 200 300; "$UI" key 25 cmd+ctrl+alt; sleep 0.6
  check "Once off, the shortcut left it at 200,300" same "$(place)" 200,300
  finish
fi

if wants toggle-pointer; then
  begin toggle-pointer
  nitfixctl enable toggle-pointer; nitfixctl hotkey toggle-pointer cmd+ctrl+alt+8
  "$UI" move 300 300
  check "The pointer was visible" same "$("$UI" pointer)" "300,300 visible"
  "$UI" key 28 cmd+ctrl+alt; sleep 0.6
  check "The shortcut hid it" same "$("$UI" pointer)" "300,300 hidden"
  "$UI" key 28 cmd+ctrl+alt; sleep 0.6
  check "The shortcut showed it again" same "$("$UI" pointer)" "300,300 visible"
  "$UI" key 28 cmd+ctrl+alt; sleep 0.6
  check "The shortcut hid it a second time" same "$("$UI" pointer)" "300,300 hidden"
  "$UI" move 320 320; sleep 0.4
  check "Moving the mouse showed it" same "$("$UI" pointer)" "320,320 visible"
  "$UI" key 28 cmd+ctrl+alt; sleep 0.6; off toggle-pointer; sleep 0.3
  check "Turning it off while hidden showed it" same "$("$UI" pointer)" "320,320 visible"
  finish
fi

if wants hide-idle-pointer; then
  begin hide-idle-pointer
  nitfixctl set hide-idle-pointer '{"seconds":2}'; nitfixctl enable hide-idle-pointer
  "$UI" move 400 400; sleep 1
  check "The pointer was visible one second after moving" same "$("$UI" pointer)" "400,400 visible"
  sleep 1.8
  check "It was hidden after two seconds" same "$("$UI" pointer)" "400,400 hidden"
  "$UI" move 420 400; sleep 0.4
  check "Moving showed it" same "$("$UI" pointer)" "420,400 visible"
  sleep 2.6
  check "It hid again" same "$("$UI" pointer)" "420,400 hidden"
  "$UI" release 420 400; sleep 0.4
  check "Releasing a button showed it" same "$("$UI" pointer)" "420,400 visible"
  sleep 2.6
  nitfixctl disable hide-idle-pointer; sleep 0.4
  check "Turning it off while hidden showed it" same "$("$UI" pointer)" "420,400 visible"
  sleep 2.6
  check "Once off, it stayed visible" same "$("$UI" pointer)" "420,400 visible"
  finish
fi


# The trackpad is a stand-in that sends finger frames, see ../input/stand-in.m.
if wants trackpad-middle-click; then
  begin trackpad-middle-click
  load_stand_in
  cat >/tmp/nitfix/clicks.html <<'HTML'
<!doctype html><title>left 0 middle 0</title><body style="height:2000px">Clicks<script>
const seen = [0, 0, 0]
addEventListener("mousedown", event => { seen[event.button]++; document.title = `left ${seen[0]} middle ${seen[1]}`; event.preventDefault() })
</script>
HTML
  osascript -e 'tell application "Finder" to close every window' >/dev/null # after a restart one covers the page
  open -a Safari /tmp/nitfix/clicks.html; within 20 in_front com.apple.Safari; sleep 2
  title() { osascript -e 'tell application "Safari" to get name of front document'; }
  # page <text>: the page counted exactly this. Reload starts at zero.
  page() { sleep 0.5; same "$(title)" "$1"; }
  fresh() { osascript -e 'tell application "Safari" to do JavaScript "location.reload()" in front document' >/dev/null 2>&1 || "$UI" key 15 cmd; sleep 1.2; }
  "$UI" move 512 450; "$UI" click 512 450; sleep 1; fresh; "$UI" click 512 450
  check "The page counts a plain click" page "left 1 middle 0"
  fresh; tap 3; touch_done
  check "Without the feature a three-finger tap does nothing" page "left 0 middle 0"
  for fingers in 3 4 5; do
    nitfixctl set trackpad-middle-click "{\"gesture\":\"tap\",\"fingers\":\"$fingers\"}"; nitfixctl enable trackpad-middle-click; sleep 0.5; fresh
    tap $fingers; touch_done
    check "A $fingers finger tap was one middle click on the page" page "left 0 middle 1"
    tap $((fingers - 1)); touch_done; tap $((fingers + 1)); touch_done
    check "One finger fewer or more was none" page "left 0 middle 1"
  done
  nitfixctl set trackpad-middle-click '{"gesture":"tap","fingers":"3"}'; sleep 0.5; fresh
  # macOS adds a left click about half a second after the tap when three fingers can drag.
  rm -f /tmp/nitfix/lifted; "$UI" click-when /tmp/nitfix/lifted 500 512 450 & sleep 0.3
  tap 3; echo "done /tmp/nitfix/lifted" >$TOUCH; wait $!
  check "The left click that macOS adds to a tap was dropped" page "left 0 middle 1"
  sleep 0.8; "$UI" click 512 450
  check "The next click of its own still worked" page "left 1 middle 1"
  fresh; { frames 3 64; frames 1 40; frames 3 64; echo "8 0"; } >$TOUCH; touch_done
  check "Tapping again while one finger stayed down was one middle click" page "left 0 middle 1"
  for fingers in 3 4 5; do
    nitfixctl set trackpad-middle-click "{\"gesture\":\"click\",\"fingers\":\"$fingers\"}"; sleep 0.5; fresh
    tap $fingers; touch_done
    check "With the click option, a $fingers finger tap was none" page "left 0 middle 0"
    frames $fingers 80 >$TOUCH; touch_done 0.1; "$UI" click 512 450
    check "A press with $fingers fingers down was a middle click and no left click" page "left 0 middle 1"
    "$UI" click 512 450
    check "A second press before the fingers lifted was none" page "left 0 middle 1"
    echo "8 0" >$TOUCH; frames $fingers 80 >$TOUCH; touch_done 0.1; "$UI" click 512 450
    check "After lifting, the next press worked" page "left 0 middle 2"
    echo "8 0" >$TOUCH; touch_done 0.1
  done
  "$UI" click 512 450
  check "A click without fingers stayed a left click" page "left 1 middle 2"
  nitfixctl disable trackpad-middle-click; fresh; frames 5 80 >$TOUCH; touch_done 0.1; "$UI" click 512 450; echo "8 0" >$TOUCH; tap 3; touch_done
  check "Once off, a press with five fingers is a left click and a tap nothing" page "left 1 middle 0"
  finish; pkill -x Safari
fi

if wants trackpad-volume; then
  begin trackpad-volume
  load_stand_in
  "$UI" volume >"$OUT/volume-before.txt"; "$UI" move 400 400
  # moved <x> <from> <to> [count]: change of the volume in 64ths from the middle
  moved() { "$UI" volume 32; sleep 0.3; slide "$@"; touch_done 0.8; awk -v v="$("$UI" volume)" 'BEGIN { print v - 32 }'; }
  more() { awk -v a="$1" -v b="$2" 'BEGIN { exit !(a > b) }'; }
  use() { nitfixctl set trackpad-volume "$1"; sleep 0.5; }
  check "Without the feature a slide changes nothing" same "$(moved 0.98 0.3 0.5)" 0
  use '{"gesture":"right-side"}'; nitfixctl enable trackpad-volume; sleep 0.5
  up=$(moved 0.98 0.3 0.5); down=$(moved 0.98 0.5 0.3)
  check "Right side: sliding up raised it ($up/64)" more "$up" 4
  check "Right side: sliding down lowered it ($down/64)" more -4 "$down"
  check "The middle and the left side did nothing" same "$(moved 0.5 0.3 0.5) $(moved 0.02 0.3 0.5)" "0 0"
  use '{"gesture":"left-side"}'; up=$(moved 0.02 0.3 0.5); down=$(moved 0.02 0.5 0.3)
  check "Left side: sliding up raised it ($up/64)" more "$up" 4
  check "Left side: sliding down lowered it ($down/64)" more -4 "$down"
  check "The right side then did nothing" same "$(moved 0.98 0.3 0.5)" 0
  for fingers in 3 4 5; do
    use "{\"gesture\":\"swipe-$fingers\"}"; up=$(moved 0.3 0.3 0.5 $fingers); down=$(moved 0.3 0.5 0.3 $fingers)
    check "$fingers fingers: up raised it ($up/64)" more "$up" 4
    check "$fingers fingers: down lowered it ($down/64)" more -4 "$down"
    check "One finger fewer did nothing" same "$(moved 0.3 0.3 0.5 $((fingers - 1)))" 0
  done
  use '{"gesture":"right-side","sensitivity":2}'; low=$(moved 0.98 0.3 0.5)
  use '{"gesture":"right-side","sensitivity":10}'; high=$(moved 0.98 0.3 0.5)
  check "The same slide moved it by $low/64 at sensitivity 2 and by $high/64 at 10" more "$high" "$low"
  check "Sensitivity 2 still moved it" more "$low" 0
  use '{"gesture":"right-side","require-shift":true}'
  check "With Shift required, a slide alone did nothing" same "$(moved 0.98 0.3 0.5)" 0
  "$UI" shift down; up=$(moved 0.98 0.3 0.5); "$UI" shift up
  check "With Shift held it raised it ($up/64)" more "$up" 4
  nitfixctl disable trackpad-volume; sleep 0.3
  check "Once off, a slide changes nothing" same "$(moved 0.98 0.3 0.5)" 0
  "$UI" volume "$(cat "$OUT/volume-before.txt")"
  finish
fi
exit $failed
