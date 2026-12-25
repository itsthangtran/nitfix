#!/bin/bash
GROUP=notifications
. "$(dirname "$0")/../input/lib.sh"
CENTER=com.apple.notificationcenterui
# Other groups stop Notification Center to keep the screen clear.
launchctl bootstrap "gui/$UID" /System/Library/LaunchAgents/com.apple.notificationcenterui.plist 2>/dev/null && sleep 3

post() { osascript -e "display notification \"$2\" with title \"$1\""; sleep 0.4; }
listed() { "$UI" tree $CENTER 14 | grep -E 'Subrole=AXNotificationCenter(Banner|Alert)'; }
shows() { listed | grep -q "$1"; }
none() { ! listed >/dev/null; }
is_open() { "$UI" tree $CENTER 14 | grep -q widget-editor-button; }
clock() { "$UI" item com.apple.MenuBarAgent com.apple.menuextra.clock; sleep 1.2; }
older() { is_open || clock; listed; clock; }
settle() { within 9 none; }

if wants clear-top-notification; then
  begin clear-top-notification
  nitfixctl enable clear-top-notification; nitfixctl hotkey clear-top-notification cmd+ctrl+alt+1
  post Older one; post Newest two
  check "Two notifications were posted and the newest was on top" within 5 shows Newest
  "$UI" key 18 cmd+ctrl+alt
  check "The shortcut closed the newest" within 3 not shows Newest
  finish; settle
fi

if wants clear-visible-notifications; then
  begin clear-visible-notifications
  nitfixctl enable clear-visible-notifications; nitfixctl hotkey clear-visible-notifications cmd+ctrl+alt+2
  post Second three; post Third four
  check "Notifications were on screen" within 5 shows Third
  "$UI" key 19 cmd+ctrl+alt
  check "The shortcut closed them within three seconds" within 3 none
  check "Notification Center stayed closed" not is_open
  finish; settle
fi

if wants click-top-notification; then
  begin click-top-notification
  nitfixctl enable click-top-notification; nitfixctl hotkey click-top-notification cmd+ctrl+alt+3
  open_text
  post Click five
  check "A notification was on screen" within 5 shows Click
  "$UI" key 20 cmd+ctrl+alt
  check "Its sender came in front of TextEdit" within 5 not in_front com.apple.TextEdit
  seen="$seen In front: $("$UI" front). "
  finish; settle; pkill -x TextEdit; pkill -x "Script Editor"
fi

if wants clear-all-notifications; then
  begin clear-all-notifications
  nitfixctl enable clear-all-notifications; nitfixctl hotkey clear-all-notifications cmd+ctrl+alt+4
  post Old six; sleep 7
  check "The first notification left the screen" none
  check "It was listed in Notification Center" has Old "$(older)"
  sleep 1; post Fresh seven
  check "A new banner was on screen" within 5 shows Fresh
  "$UI" key 21 cmd+ctrl+alt
  check "The shortcut opened Notification Center" within 4 is_open
  check "It closed again by itself" within 12 not is_open
  sleep 0.5
  check "No banner was left" none
  check "Nothing was left in Notification Center" same "$(older)" ""
  finish; settle
fi

if wants dismiss-automation-notices; then
  begin dismiss-automation-notices
  post "Running your automation" ""
  within 5 shows Running; sleep 1.5
  check "Without the feature the notice stayed" shows Running
  settle
  nitfixctl enable dismiss-automation-notices; sleep 0.5
  post "Other news" eight
  within 5 shows Other; sleep 1.6
  check "Another notification stayed" shows Other
  settle
  "$UI" windows | grep -c Notification >"$OUT/notice-windows.txt"
  post "Running your automation" ""; sleep 1.6
  check "The notice closed by itself within two seconds" not shows Running
  check "It is not listed in Notification Center either" not grep -q "Running your automation" <<<"$(older)"
  settle
  nitfixctl disable dismiss-automation-notices
  post "Running your automation" ""
  within 5 shows Running; sleep 1.5
  check "Once off, the notice stayed again" shows Running
  finish; settle
fi
exit $failed
