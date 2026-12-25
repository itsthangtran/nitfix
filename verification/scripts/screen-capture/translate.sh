# capture-translate to another language. Needs Apple's language models.
. /tmp/nitfix/scripts/media/lib.sh
pic=/tmp/sample.png; osascript -l JavaScript /tmp/nitfix/scripts/screen-capture/sample.js $pic x; open -a Preview $pic; sleep 4
read -r x y w h <<<"$(osascript -e 'tell application "System Events" to tell process "Preview" to get {position, size} of window 1' | tr -d ,)"
T=capture-translate; hotkey $T r; nitfixctl set $T '{"target-language":"es"}'
press 15; sleep 1.2; drive drag $((x + 8)) $((y + 60)) $((x + w - 8)) $((y + h - 8)); sleep 4; shot translate-1; sleep 25; shot translate-2; axdump nitfix 4 | grep -A8 Translation
log show --last 1m --predicate 'process == "nitfix" AND subsystem CONTAINS "nitfix"' --style compact | tail -5; killall Preview
