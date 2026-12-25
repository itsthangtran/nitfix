# quicklook-mute: Space on a movie in Finder. A loopback device tells what really plays.
. /tmp/nitfix/scripts/media/lib.sh
loopback_on 2ch; hole=$(device "BlackHole 2ch"); drive set-output "$hole"; osascript -e 'set volume output volume 100 without output muted'
Q=quicklook-mute; rm -f ~/Desktop/*.mov; for name in one two; do cp /tmp/nitfix/scripts/audio/tone.mov ~/Desktop/$name.mov; done
osascript -e 'tell application "Finder"' -e activate -e 'close every window' -e 'open (path to desktop)' -e 'set current view of front window to list view' -e 'select (POSIX file "/Users/admin/Desktop/one.mov")' -e end >/dev/null; sleep 1.5
silent() { local level; level=$(drive hear "$hole"); echo "    level $level"; [ "$level" = 0.0000 ]; }
loud() { ! silent; }
away() { drive move 60 740; }; over() { drive move 505 355; drive move 512 360; sleep 0.7; }
movie() { axdump Finder 6 | grep -q 'Movie preview'; }; no_movie() { ! movie; }
titled() { axdump Finder 3 | awk '/AXWindow/ {on = /Quick Look/} on' | grep -q "AXStaticText.*=$1"; }
close_it() { drive key 49; until_true 5 no_movie; sleep 0.5; }
# A cold Quick Look shows an info card without sound, which would pass every check for silence.
open_it() { drive key 49; check $Q "a movie view opens" until_true 10 movie; sleep 2; }
away; for try in 1 2 3; do drive key 49; until_true 10 movie && break; echo "  no movie view yet ($try)"; drive key 49; sleep 3; done; close_it
check $Q "nothing plays before" silent
open_it; check $Q "off: the preview is heard" loud; close_it
nitfixctl enable $Q; sleep 1
open_it; check $Q "on: the preview is silent" silent; shot quicklook-on
check $Q "the pointer is back where it was" eq "$(drive pointer)" "60 740"
drive key 125; check $Q "the next movie shows" until_true 5 titled two.mov; sleep 2; check $Q "the next movie is silent too" silent
over; click_on Finder '|mute|'; away; sleep 0.3; check $Q "sound can be turned on by hand" loud; close_it
over; open_it; check $Q "silent with the pointer on the movie" silent; close_it; away
osascript -e 'set volume output volume 100'; (sleep 0.5; afplay /System/Library/Sounds/Submarine.aiff) & check $Q "other sound is still heard" loud
nitfixctl disable $Q; sleep 0.5; open_it; check $Q "off again: the preview is heard" loud; close_it
rm ~/Desktop/*.mov; loopback_off; verdict $Q
log show --last 2m --predicate 'process == "nitfix" AND subsystem CONTAINS "nitfix"' --style compact | tail -5
