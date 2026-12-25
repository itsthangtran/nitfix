#!/bin/bash
GROUP=menu-bar
. "$(dirname "$0")/../input/lib.sh"
"$UI" move 500 700

# toggle <slug> <key code> <key> <pattern of its open window>
toggle() {
  nitfixctl enable "$1"; nitfixctl hotkey "$1" "cmd+ctrl+alt+$3"
  check "The window was closed" not window "$4"
  "$UI" key "$2" cmd+ctrl+alt
  check "The shortcut opened it" within 6 window "$4"
  sleep 1; screencapture -x "$OUT/$1.png"; "$UI" windows >"$OUT/$1-windows.txt"
  check "The state reads on" same "$(state "$1")" on
  "$UI" key "$2" cmd+ctrl+alt
  check "The shortcut closed it" within 6 not window "$4"
  nitfixctl disable "$1"; "$UI" key "$2" cmd+ctrl+alt; sleep 1.5
  check "Once off, the shortcut opened nothing" not window "$4"
}

if wants toggle-weather-window; then
  begin toggle-weather-window
  nitfixctl enable toggle-weather-window
  check "Without the menu bar item it says how to turn it on" has "Menu Bar first" "$(nitfixctl run toggle-weather-window 2>&1)"
  open /System/Applications/Weather.app/Contents/Library/LoginItems/WeatherMenu.app; sleep 4
  toggle toggle-weather-window 18 1 '^Weather[^|]*\|[^|]*\|(25|101)\|[0-9]+\|[0-9]{3}'
  finish; pkill -x WeatherMenu
fi

if wants toggle-passwords-window; then
  begin toggle-passwords-window
  open /System/Applications/Passwords.app/Contents/Library/LoginItems/PasswordsMenuBarExtra.app; sleep 4
  toggle toggle-passwords-window 19 2 '^Passwords[^|]*\|[^|]*\|(25|101)\|[0-9]+\|[0-9]{3}'
  finish; pkill -f PasswordsMenuBarExtra
fi

if wants toggle-now-playing-window; then
  begin toggle-now-playing-window
  say -o /tmp/nitfix/long.aiff "$(yes 'one two three four five six seven' | head -30 | tr '\n' ' ')"
  open -a "QuickTime Player" /tmp/nitfix/long.aiff; within 15 in_front com.apple.QuickTimePlayerX; sleep 2
  "$UI" key 49; sleep 3
  "$UI" items com.apple.MenuBarAgent >"$OUT/menu-bar-items.txt"
  toggle toggle-now-playing-window 20 3 '^MenuBarAgent\|[^|]*\|101\|[0-9]+\|[0-9]{3}'
  finish; pkill -x "QuickTime Player"
fi
exit $failed
