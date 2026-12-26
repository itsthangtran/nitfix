# ios-notifications-toggle: clicks the menu item and reads the switch in System Settings. No iPhone is connected.
. /tmp/nitfix/scripts/media/lib.sh
I=ios-notifications-toggle; item="Toggle iPhone notifications"
closed() { ! pgrep -x "System Settings" >/dev/null; }
# What macOS shows: 1 is on. Opens System Settings, which also makes Nitfix forget what it knew.
macos() {
  open "x-apple.systempreferences:com.apple.Notifications-Settings.extension?RemoteNotifications"; sleep 5
  drive tree "System Settings" 16 | grep -A3 "=Allow notifications from iPhone" | grep -m1 AXSwitch | sed 's/.*=//'
  [ -z "${1:-}" ] || shot "$1"; killall "System Settings"; until_true 8 closed; sleep 1
}
marked() { tray | grep -q "\"title\":\"$item\",*[^}]*\"checked\":true\|\"checked\":true[^}]*\"title\":\"$item\""; }
unmarked() { ! marked; }
click_item() { tray "$item"; until_true 5 eval '! closed'; until_true 15 closed; sleep 1; }

drive press UserNotificationCenter Allow; killall "System Settings" 2>/dev/null; until_true 8 closed
first=$(macos); echo "  macOS says $first at the start"; check $I "macOS has the switch" [ "$first" = 0 -o "$first" = 1 ]
nitfixctl enable $I; sleep 1; check $I "no check mark while the state is not known" unmarked
[ "$first" = 1 ] && click_item
click_item; check $I "clicked while off: the menu shows a check mark" marked; check $I "and macOS has it on" eq "$(macos iphone-on)" 1
check $I "System Settings was opened: no check mark until Nitfix reads again" unmarked
click_item; check $I "clicked while on: no check mark" unmarked; check $I "and macOS has it off" eq "$(macos iphone-off)" 0
click_item; check $I "clicked again: check mark" marked; click_item; check $I "and once more, now from a known state: none" unmarked; check $I "macOS has it off" eq "$(macos)" 0
[ "$first" = 1 ] && click_item; check $I "the first state is back" eq "$(macos)" "$first"
nitfixctl disable $I; verdict $I
log show --last 4m --predicate 'process == "nitfix" AND subsystem CONTAINS "nitfix"' --style compact | tail -8
