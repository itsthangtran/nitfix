#!/bin/bash
GROUP=utilities
. "$(dirname "$0")/../input/lib.sh"

# lock <slug>: what cleaning and cat mode share. Leaves TextEdit in front with the lock off.
lock() {
  stand_in SecureApp app-secure
  check "It refused to start during Secure Keyboard Entry and named the app" has SecureApp "$(nitfixctl run "$1" --args '{"state":"on"}' 2>&1)"
  check "Nothing was locked" same "$(state "$1")" off
  pkill -x SecureApp; sleep 0.7
  open_text; "$UI" type before; sleep 0.4
  check "Typing worked before" same "$(typed)" before
  "$UI" move 300 300
  "$UI" listen >"$OUT/$1-keys.txt" & listener=$!; sleep 0.7
  check "The lock started" same "$(nitfixctl run "$1" --args '{"state":"on"}')" on
  sleep 0.7; screencapture -x "$OUT/$1.png"; "$UI" windows >"$OUT/$1-windows.txt"
  "$UI" type lost; "$UI" key 13 cmd; "$UI" click 300 300; sleep 0.4
  check "No key or click reached an app" same "$(cat "$OUT/$1-keys.txt")" ""
  check "The document was unchanged" same "$(typed)" before
}
# unlock <slug>
unlock() {
  "$UI" command 5; sleep 2.3; "$UI" command 1; sleep 0.4
  check "Five presses, a pause and one more did not end it" same "$(state "$1")" on
  "$UI" command 3; "$UI" key 0; "$UI" command 3; sleep 0.4
  check "Another key in between restarted the count" same "$(state "$1")" on
  sleep 2.2; "$UI" command 6; sleep 0.6
  kill $listener
  check "Six quick presses of Command ended it" same "$(state "$1")" off
  "$UI" type after; sleep 0.5
  check "Typing worked again" same "$(typed)" beforeafter
  nitfixctl run "$1" --args '{"state":"on"}' >/dev/null; sleep 0.4; nitfixctl disable "$1"; sleep 0.4
  "$UI" type x; sleep 0.5
  check "Turning it off also ended the lock" same "$(typed)" beforeafterx
  # TextEdit itself hides the pointer while typing.
  pkill -x TextEdit; sleep 1
  check "The pointer was visible" has visible "$("$UI" pointer)"
}

if wants cleaning-mode; then
  begin cleaning-mode
  nitfixctl enable cleaning-mode; lock cleaning-mode
  sips -s format bmp -z 60 100 "$OUT/cleaning-mode.png" --out /tmp/nitfix/black.bmp >/dev/null
  bright=$(tail -c +200 /tmp/nitfix/black.bmp | od -An -v -tu1 | tr -s ' ' '\n' | awk '$1 != "" && $1 != 255 && $1 > 40 { n++ } END { print n + 0 }')
  check "The screen was black apart from the hint ($bright bright values of 24000)" test "$bright" -lt 1200
  unlock cleaning-mode
  nitfixctl enable cleaning-mode; nitfixctl run cleaning-mode --args '{"state":"on"}' >/dev/null; sleep 0.5
  check "The lock hid it" has hidden "$("$UI" pointer)"
  "$UI" command 6; sleep 0.6
  check "Ending the lock showed it" has visible "$("$UI" pointer)"
  check "No black window was left" not window '^Nitfix\|[^|]*\|[0-9]{3,}\|'
  finish; pkill -x TextEdit
fi

if wants cat-mode; then
  begin cat-mode
  nitfixctl enable cat-mode; lock cat-mode
  check "No window covered the screen" not grep -qE '^Nitfix\|[^|]*\|[0-9]+\|[0-9]{4}\|[0-9]{3,}' "$OUT/cat-mode-windows.txt"
  unlock cat-mode
  finish; pkill -x TextEdit
fi

if wants keep-awake; then
  begin keep-awake
  held() { pmset -g assertions | grep nitfix | grep -oE 'PreventUserIdle(Display|System)Sleep' | sort -u | tr '\n' ' '; }
  mode() { nitfixctl run keep-awake --args '{"state":"mode"}'; }
  nitfixctl enable keep-awake
  check "Nothing kept the Mac awake" same "$(held)" ""
  check "It turned on" same "$(nitfixctl run keep-awake)" on
  check "It keeps the display on" has PreventUserIdleDisplaySleep "$(held)"
  check "The mode reads display" same "$(mode)" display
  check "It turned off" same "$(nitfixctl run keep-awake)" off
  check "The assertion was gone" same "$(held)" ""
  nitfixctl run keep-awake --args '{"option":true}' >/dev/null
  check "Option chose the other mode once" same "$(mode)$(held)" "systemPreventUserIdleSystemSleep "
  nitfixctl disable keep-awake; sleep 0.3
  check "Turning it off ended it" same "$(held)" ""
  finish
fi

if wants default-browser; then
  begin default-browser
  app=~/Applications/FakeBrowser.app; register=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister
  mkdir -p $app/Contents/MacOS $app/Contents/Resources; cp "$UI" $app/Contents/MacOS/FakeBrowser
  cat >$app/Contents/Info.plist <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict><key>CFBundleIdentifier</key><string>test.FakeBrowser</string><key>CFBundleName</key><string>FakeBrowser</string><key>CFBundleExecutable</key><string>FakeBrowser</string><key>CFBundlePackageType</key><string>APPL</string><key>CFBundleURLTypes</key><array><dict><key>CFBundleURLName</key><string>Web</string><key>CFBundleURLSchemes</key><array><string>http</string><string>https</string></array></dict></array><key>CFBundleDocumentTypes</key><array><dict><key>CFBundleTypeRole</key><string>Viewer</string><key>LSItemContentTypes</key><array><string>public.html</string><string>public.xhtml</string></array></dict></array></dict></plist>
PLIST
  codesign --force --sign - $app; $register -f $app; sleep 3
  safari="com.apple.Safari com.apple.Safari com.apple.Safari" fake="test.FakeBrowser test.FakeBrowser test.FakeBrowser"
  is_default() { [ "$("$UI" browser)" = "$1" ]; }
  "$UI" notes io.github.itsthangtran.nitfix.defaultBrowserDidChange >"$OUT/browser-notes.txt" & listener=$!
  nitfixctl enable default-browser
  "$UI" browser >"$OUT/browser-before.txt"
  check "Safari was the default" is_default "$safari"
  check "The list has both browsers" has test.FakeBrowser "$(nitfixctl run default-browser --args '{"list":true}')"
  nitfixctl run default-browser --args '{"bundle":"test.FakeBrowser"}' >/dev/null
  check "http, https and web pages moved to the new browser without a click" within 12 is_default "$fake"
  sleep 0.7
  check "No system prompt was left open" not window '^CoreServicesUIAgent\|'
  check "One notification was posted" same "$(wc -l <"$OUT/browser-notes.txt" | tr -d ' ')" 1
  nitfixctl run default-browser --args '{"bundle":"com.apple.Safari"}' >/dev/null
  check "It moved back to Safari" within 12 is_default "$safari"
  kill $listener; $register -u $app; rm -rf $app
  finish
fi

# Not a catalog row, so it prints a result but writes no evidence.
if wants failure-alerts; then
  alerts() { "$UI" tree com.apple.UserNotificationCenter 4 | grep -c "Run shortcuts from the menu did not work"; }
  one() { [ "$(alerts)" = 1 ]; }
  nitfixctl enable run-shortcuts-menu; nitfixctl hotkey run-shortcuts-menu cmd+ctrl+alt+6
  nitfixctl set run-shortcuts-menu '{"shortcuts":["Nitfix missing shortcut"]}'
  before=$(alerts); "$UI" key 22 cmd+ctrl+alt
  within 20 one; appeared=$?; sleep 2; open=$(alerts)
  osascript -e 'tell application "System Events" to tell process "UserNotificationCenter" to click button "OK" of window 1' >/dev/null
  sleep 2; left=$(alerts)
  if [ "$before $appeared $open $left" = "0 0 1 0" ]; then
    echo "PASS failure-alerts  The shortcut key of a missing favorite showed one alert, and none after OK."
  else
    echo "FAIL failure-alerts  before=$before appeared=$appeared open=$open left=$left"; failed=1
  fi
  nitfixctl set run-shortcuts-menu null; off run-shortcuts-menu
fi
exit $failed
