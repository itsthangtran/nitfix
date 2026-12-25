# quicklook-mute: Space on a movie in Finder, with and without the pointer over it. Listens to what the Mac plays.
. /tmp/nitfix/scripts/media/lib.sh
grant AudioCapture
Q=quicklook-mute; cp /tmp/nitfix/scripts/audio/tone.mov ~/Desktop/tone.mov
osascript -e 'tell application "Finder"' -e activate -e 'reveal (POSIX file "/Users/admin/Desktop/tone.mov")' -e end >/dev/null; sleep 1.5
labels() { axdump Finder 6 | grep -i mute | tr -s ' '; }
silent() { local level; level=$(drive level); echo "    level $level"; [ "$level" = 0.0000 ]; }
loud() { ! silent; }
away() { drive move 60 740; }; over() { drive move 505 355; drive move 512 360; }
preview() { drive key 49; sleep 3; }; close() { drive key 49; sleep 1.5; }
away; check $Q "nothing plays before" silent
preview; check $Q "off: the preview is heard" loud; close
nitfixctl enable $Q; sleep 1
preview; check $Q "on, pointer away: silent" silent; over; sleep 1; labels; shot quicklook-away; close; away
over; preview; check $Q "on, pointer over the movie: silent" silent; labels; shot quicklook-over; close; away
afplay /System/Library/Sounds/Submarine.aiff & check $Q "other sound is still heard" loud
nitfixctl disable $Q; sleep 0.5; preview; check $Q "off again: heard" loud; close; rm ~/Desktop/*.mov; verdict $Q
log show --last 2m --predicate 'process == "nitfix" AND subsystem CONTAINS "nitfix"' --style compact | tail -5
