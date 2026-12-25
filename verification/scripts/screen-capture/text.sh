# capture-text and capture-translate. The first recognition after a start of macOS loads its models for minutes.
. /tmp/nitfix/scripts/media/lib.sh
pic=/tmp/sample.png; osascript -l JavaScript /tmp/nitfix/scripts/screen-capture/sample.js $pic x
open -a Preview $pic; sleep 4
read -r x y w h <<<"$(osascript -e 'tell application "System Events" to tell process "Preview" to get {position, size} of window 1' | tr -d ,)"
hotkey capture-text t; hotkey capture-translate r
region() { sleep 1.2; drive drag $((x + 8)) $((y + 60)) $((x + w - 8)) $((y + h - 8)); }
clip() { pbpaste | grep -qF -- "$1"; }
T=capture-text; echo none | pbcopy; press 17; region; start=$SECONDS
check $T "the text is copied" until_true 225 clip "Nitfix reads 4217"; echo "  after $((SECONDS - start)) s: $(pbpaste)"; sleep 0.3; shot capture-text
echo none | pbcopy; press 17; sleep 1; drive key 53; sleep 1; check $T "Escape keeps the clipboard" eq "$(pbpaste)" none; verdict $T
press 15; region; sleep 8; shot translate; windows nitfix; killall Preview
log show --last 5m --predicate 'process == "nitfix" AND subsystem CONTAINS "nitfix"' --style compact | tail -5
