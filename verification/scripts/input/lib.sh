# Sourced by the scripts of the keyboard, pointer, utilities, menu-bar and notifications groups.
# Set GROUP first. Arguments of the script limit the run to those slugs.
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
UI=/tmp/nitfix/ui
ONLY="$*"
[ -x "$UI" ] || clang -fobjc-arc -w -framework AppKit -framework ApplicationServices -framework Carbon -o "$UI" "$here/ui.m" || exit 1
# Screenshots make macOS ask once more, in front of everything.
[ -z "$("$UI" tree com.apple.UserNotificationCenter 1)" ] || osascript -e 'tell application "System Events" to tell process "UserNotificationCenter" to click button "Allow" of window 1' >/dev/null
# A password prompt that an earlier run left open turns Secure Keyboard Entry on.
pgrep -xq SecurityAgent && { sudo killall -9 SecurityAgent; sudo killall authd; sleep 1.5; }
failed=0
: >"$OUT/results-$GROUP.txt"

wants() { [ -z "$ONLY" ] || [[ " $ONLY " == *" $1 "* ]]; }
begin() { slug=$1 problem='' seen=''; }
# An action keeps answering its hotkey while its menu row is off, so both have to go.
off() { nitfixctl disable "$1"; nitfixctl hotkey "$1" none; }
# check <what> <command...>: the command must succeed.
check() {
  local what=$1; shift
  if "$@"; then seen="$seen$what. "; else problem="${problem:-$what}"; echo "  no: $what" >&2; fi
}
finish() {
  off "$slug" >/dev/null
  if [ -z "$problem" ]; then
    echo "PASS $slug  $seen"
    echo "$slug|$seen" >>"$OUT/results-$GROUP.txt"
  else
    echo "FAIL $slug  $problem"
    screencapture -x "$OUT/fail-$slug.png"
    failed=1
  fi
}

same() { [ "$1" = "$2" ] || { echo "  got '$1', wanted '$2'" >&2; return 1; }; }
not() { ! "$@"; }
has() { grep -qF -- "$1" <<<"$2" || { echo "  '$1' is not in '$2'" >&2; return 1; }; }
within() { # within <seconds> <command...>
  local end=$((SECONDS + $1)); shift
  until "$@" 2>/dev/null; do [ $SECONDS -ge $end ] && return 1; sleep 0.15; done
}
in_front() { [ "$("$UI" front)" = "$1" ]; }
place() { "$UI" pointer | cut -d' ' -f1; }
window() { "$UI" windows | grep -qE "$1"; }
state() { nitfixctl run "$1" --args '{"state":"get"}'; }

# An empty TextEdit document in front.
open_text() {
  pkill -x TextEdit; sleep 0.5
  : >/tmp/nitfix/text.txt
  open -e /tmp/nitfix/text.txt
  within 15 in_front com.apple.TextEdit; sleep 1
}
typed() { "$UI" text com.apple.TextEdit; }

# stand_in <name> <mode>: a real app that runs one of ui's app modes.
stand_in() {
  local app=/tmp/nitfix/$1.app
  mkdir -p "$app/Contents/MacOS"
  cat >"$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict><key>CFBundleIdentifier</key><string>test.$1</string><key>CFBundleName</key><string>$1</string><key>CFBundleExecutable</key><string>$1</string><key>CFBundlePackageType</key><string>APPL</string></dict></plist>
PLIST
  cp "$UI" "$app/Contents/MacOS/$1"
  open -n "$app" --args "$2"
  within 8 pgrep -xq "$1"; sleep 1.5
}
