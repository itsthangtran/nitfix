# quicklook-mute: Space on a movie in Finder.
. /tmp/nitfix/scripts/media/lib.sh
Q=quicklook-mute; cp /tmp/nitfix/scripts/audio/tone.mov ~/Desktop/tone.mov; cp ~/Desktop/tone.mov ~/Desktop/tune.mov
osascript -e 'tell application "Finder"' -e activate -e 'reveal (POSIX file "/Users/admin/Desktop/tone.mov")' -e end >/dev/null; sleep 1.5
dump() { axdump Finder 3 | grep -i 'mute' | grep -v AXMenu; }
sound_on() { dump | grep -q '|mute|'; }
muted() { dump | grep -q '|unmute|'; }
drive key 49; check $Q "off: the preview has sound" until_true 6 sound_on; sleep 2; dump; check $Q "off: it keeps its sound" sound_on; drive key 49; sleep 1.5
nitfixctl enable $Q; sleep 1; drive key 49; check $Q "on: the preview is muted" until_true 6 muted; dump; shot quicklook-muted
check $Q "the Mac itself is not muted" eq "$(osascript -e 'output muted of (get volume settings)')" false
drive key 125; sleep 3; dump; check $Q "the next movie is muted too" muted
click_on Finder '|unmute|' ; sleep 2; check $Q "sound can be turned on by hand" sound_on
drive key 49; sleep 1.5; nitfixctl disable $Q; drive key 49; sleep 3; check $Q "off again: the preview has sound" sound_on; drive key 49
rm ~/Desktop/*.mov; verdict $Q
log show --last 2m --predicate 'process == "nitfix" AND subsystem CONTAINS "nitfix"' --style compact | tail -5
