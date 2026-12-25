# capture-translate: English on the screen to Spanish. Downloads Apple's language models when they are missing.
. /tmp/nitfix/scripts/media/lib.sh
T=capture-translate
sheet() { drive tree "System Settings" 20 | grep "$1"; }; missing() { sheet '|Download||\(en_US\|es_ES\)|'; }
open "x-apple.systempreferences:com.apple.Localization-Settings.extension"; sleep 5
drive press "System Settings" "Translation Languages"; until_true 15 eval 'sheet "|es_ES|\|=Spanish" >/dev/null'
for id in en_US es_ES; do missing | grep -q $id && { echo "  downloading $id"; drive press "System Settings" $id; sleep 2; }; done
until_true 150 eval 'sheet "=Spanish\|=English (US)" >/dev/null && ! sheet "|\(en_US\|es_ES\)|" >/dev/null'; sheet '=English (US)\|=Spanish\|_US|\|_ES|' | cut -c1-120; shot languages; killall "System Settings"
pic=/tmp/sample.png; osascript -l JavaScript /tmp/nitfix/scripts/screen-capture/sample.js $pic x; open -a Preview $pic; sleep 4
read -r x y w h <<<"$(osascript -e 'tell application "System Events" to tell process "Preview" to get {position, size} of window 1' | tr -d ,)"
panel() { axdump nitfix 5 | awk '/AXWindow/ {on = /Translation/} on'; }; shown() { panel | grep -q "$1"; }; gone() { ! panel | grep -q .; }
select_text() { sleep 1.2; drive drag $((x + 8)) $((y + 60)) $((x + w - 8)) $((y + h - 8)); }
echo before | pbcopy; hotkey $T r; nitfixctl set $T '{"target-language":"es"}'
check $T "no panel before" gone
press 15; select_text; check $T "the panel says English to Spanish" until_true 40 shown "English to Spanish"; sleep 1; shot translate-es; panel | cut -c1-150
check $T "the clipboard is untouched so far" clip_is before
drive press nitfix "Copy translation"; sleep 0.7; text=$(pbpaste); echo "  translation: $text"
check $T "the text is translated" eval '[ "$text" != before ] && [[ "$text" == *4217* ]] && [[ "$text" != *reads* ]]'
nitfixctl hotkey $T none; verdict $T; killall Preview
log show --last 3m --predicate 'process == "nitfix" AND subsystem CONTAINS "nitfix"' --style compact | tail -5
