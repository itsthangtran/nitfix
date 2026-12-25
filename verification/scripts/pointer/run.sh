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

# Only when asked for: a guest that stays locked has to restart.
if [[ " $ONLY " == *" center-pointer-on-wake "* ]]; then
  begin center-pointer-on-wake
  is_locked() { ioreg -n Root -d1 -a | grep -A1 CGSSessionScreenIsLocked | grep -q true; }
  # Locks with Control+Command+Q and unlocks by typing the password of the guest.
  lock_and_unlock() {
    "$UI" move 200 300; "$UI" key 12 ctrl+cmd
    within 6 is_locked || return 1
    sleep 3; "$UI" key 49; sleep 1.5; "$UI" type admin; "$UI" key 36
    # A guest that stays locked would block everyone else.
    within 12 not is_locked || { screencapture -x "$OUT/locked.png"; sudo shutdown -r now; exit 1; }
    sleep 2
  }
  check "Without the feature, unlocking worked" lock_and_unlock
  check "and left the pointer away from the middle ($(place))" not same "$(place)" "$middle"
  nitfixctl enable center-pointer-on-wake
  check "With it, the screen was locked and unlocked" lock_and_unlock
  check "and the pointer was at $middle, the middle of the display" same "$(place)" "$middle"
  finish
fi
exit $failed
