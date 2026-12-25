# mute-mic-while-typing, with a loopback device as the microphone.
. /tmp/nitfix/scripts/media/lib.sh
loopback_on 2ch; state() { drive input-muted | cut -d' ' -f1; }; mic_is() { [ "$(state)" = "$1" ]; }
W=mute-mic-while-typing; killall TextEdit 2>/dev/null; echo > /tmp/typing.txt; open -a TextEdit /tmp/typing.txt; sleep 2
type_some() { for n in $(seq "$1"); do drive key 0; sleep 0.12; done; }
drive record 150 & sleep 1.5; type_some 5; check $W "off: typing leaves it on" mic_is 0
nitfixctl enable $W; sleep 1; read -r on gaps off <<<"$(drive typing-mute)"; echo "  muted after $on ms, open between keys $gaps ms, back $off ms after the last key"
check $W "on: typing mutes" [ "$on" -ge 0 ]; check $W "stays muted between keys" [ "$gaps" -eq 0 ]; check $W "back on shortly after the last key" [ "$off" -ge 300 -a "$off" -le 2000 ]
type_some 3; nitfixctl disable $W; sleep 0.3; check $W "turning it off unmutes at once" mic_is 0; type_some 5; check $W "off again: typing leaves it on" mic_is 0
pkill -f "media-drive record"; sleep 1; nitfixctl enable $W; sleep 1; type_some 5; check $W "an unused microphone is left alone" mic_is 0; nitfixctl disable $W; verdict $W
killall TextEdit; loopback_off
log show --last 4m --predicate 'process == "nitfix" AND subsystem CONTAINS "nitfix"' --style compact | tail -8
