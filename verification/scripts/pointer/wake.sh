# center-pointer-on-wake: after an unlock, and after the display slept without a lock.
. /tmp/nitfix/scripts/media/lib.sh
P=center-pointer-on-wake; middle=$(osascript -l JavaScript -e 'ObjC.import("AppKit"); const f = $.NSScreen.screens.objectAtIndex(0).frame.size; `${f.width / 2} ${f.height / 2}`')
place() { drive pointer; }; centered() { [ "$(place)" = "$middle" ]; }; elsewhere() { ! centered; }
round() { drive move 60 740; sleep 0.5; lock || return 1; sleep 1.5; unlock || return 1; sleep 2.5; }
nap() { drive move 60 740; pmset displaysleepnow; sleep 5; caffeinate -u -t 3; sleep 2; }
sysadminctl -screenLock immediate -password admin 2>/dev/null
check $P "off: the guest locks and unlocks" round; check $P "off: the pointer stays where the unlock click was" elsewhere; echo "    $(place), middle $middle"
nitfixctl enable $P; sleep 0.5
check $P "on: the guest locks and unlocks" round; check $P "on: the pointer is in the middle" centered; echo "    $(place)"
drive move 60 740; sleep 2; check $P "on: it is not held there" elsewhere
nitfixctl disable $P; check $P "off again: the guest locks and unlocks" round; check $P "off again: the pointer stays" elsewhere
sysadminctl -screenLock off -password admin 2>/dev/null; nitfixctl enable $P; sleep 0.5; nap; echo "  display wake without a lock: $(place)"
nitfixctl disable $P; verdict $P; locked && echo "LANE LOCKED"
