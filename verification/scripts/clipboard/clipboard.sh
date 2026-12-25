# clear-clipboard, auto-clear-clipboard, disable-universal-clipboard.
. /tmp/nitfix/scripts/media/lib.sh
C=clear-clipboard; hotkey $C x; echo secret | pbcopy; press 7; sleep 1
check $C "the hotkey clears it" eq "$(pbpaste)" ""; check $C "nothing is left" eq "$(osascript -e 'clipboard info')" ""; verdict $C

U=disable-universal-clipboard; key="com.apple.coreservices.useractivityd ClipboardSharingEnabled"
pid=$(pgrep -x useractivityd); check $U "off: no setting" [ -z "$(defaults read $key 2>/dev/null)" ]
nitfixctl enable $U; sleep 2; check $U "on: sharing is off" eq "$(defaults read $key)" 0
check $U "the service restarted" [ "$(pgrep -x useractivityd)" != "$pid" ]
osascript -e 'tell application "Nitfix" to quit' 2>/dev/null || pkill -x nitfix; sleep 3
check $U "Nitfix has quit" [ -z "$(pgrep -x nitfix)" ]; check $U "still off without Nitfix" eq "$(defaults read $key)" 0
open /Applications/Nitfix.app; until_true 15 nitfixctl ping; nitfixctl disable $U; sleep 2
check $U "off again: the setting is gone" [ -z "$(defaults read $key 2>/dev/null)" ]; verdict $U

A=auto-clear-clipboard
echo stays | pbcopy; sleep 1; nitfixctl enable $A; echo first | pbcopy; sleep 30; echo second | pbcopy; sleep 40
check $A "a new copy starts a new minute" eq "$(pbpaste)" second
empty() { [ -z "$(pbpaste)" ]; }
sleep 17; check $A "still there after 57 seconds" eq "$(pbpaste)" second
check $A "gone after a minute" until_true 8 empty
nitfixctl disable $A; echo third | pbcopy; sleep 66; check $A "off again: it stays" eq "$(pbpaste)" third; verdict $A
exit $FAILED
