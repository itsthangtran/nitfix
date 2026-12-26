# block-music-launch and media-keys-target with Music. Grants Nitfix and the guest agent Automation of Music first.
. /tmp/nitfix/scripts/media/lib.sh
grant AppleEvents com.apple.Music
running() { pgrep -x Music >/dev/null; }; stopped() { ! running; }
stop() { killall Music 2>/dev/null; until_true 8 stopped; sleep 1; }
stop; B=block-music-launch
drive media 16; check $B "off: the play key opens Music" until_true 12 running; sleep 3; shot music-first; windows Music; stop; sleep 11
nitfixctl enable $B; sleep 1; drive media 16; until_true 8 running && echo "  Music started"; check $B "on: Music quits again" until_true 8 stopped; sleep 4; check $B "on: and stays closed" stopped
sleep 8; drive click 700 400; open -a Music; check $B "on: opening it by hand works" until_true 10 running; sleep 4; check $B "on: and it stays open" running; stop
nitfixctl set $B '{"only-media-keys":false}'; drive click 700 400; open -a Music; sleep 5; check $B "always: it quits" until_true 5 stopped
drive hold-shift 9 & sleep 0.5; open -a Music; sleep 6; check $B "always, with Shift held: Music opens" running; wait $!; sleep 2; check $B "and stays open after that" running; stop
nitfixctl set $B '{"only-media-keys":false,"launch-instead":"com.apple.TextEdit"}'; killall TextEdit 2>/dev/null; open -a Music; other() { pgrep -x TextEdit >/dev/null; }
check $B "always: another app opens instead" until_true 10 other; killall TextEdit; nitfixctl disable $B; sleep 1
open -a Music; sleep 4; check $B "off again: Music opens" running; verdict $B

K=media-keys-target; cp /tmp/nitfix/scripts/audio/tone.mov /tmp/one.mov; for name in one two; do afconvert -f m4af -d aac /tmp/one.mov /tmp/$name.m4a; done
osascript -e 'with timeout of 20 seconds' -e 'tell application "Music" to add {POSIX file "/tmp/one.m4a", POSIX file "/tmp/two.m4a"}' -e 'end timeout'; sleep 2; shot music-library
player() { osascript -e 'with timeout of 5 seconds' -e 'tell application "Music" to get player state as text' -e 'end timeout' 2>&1; }
is() { [ "$(player)" = "$1" ]; }; song() { osascript -e 'tell application "Music" to get name of current track' 2>&1; }
osascript -e 'tell application "Music" to play playlist 1'; sleep 2; player; song; osascript -e 'tell application "Music" to pause'
open -a TextEdit; sleep 2; nitfixctl enable $K; sleep 1; drive media 16; check $K "play starts Music in the background" until_true 6 is playing
check $K "TextEdit stays in front" eq "$(osascript -e 'tell application "System Events" to get name of first process whose frontmost is true')" TextEdit
before=$(song); drive media 17; sleep 2; check $K "next goes to the other song" [ "$(song)" != "$before" ]
second=$(song); osascript -e 'tell application "Music" to set player position to 10'; drive media 18; sleep 1.5
check $K "previous goes to the start of the song" eq "$(song) $(osascript -e 'tell application "Music" to (player position < 8)')" "$second true"
drive media 18; sleep 1.5; check $K "previous again goes to the song before" eq "$(song)" "$before"
drive media 16; check $K "play again pauses" until_true 6 is paused
stop; drive media 16; check $K "opens Music when it is closed" until_true 15 running
nitfixctl disable $K; stop; killall TextEdit; verdict $K
log show --last 4m --predicate 'process == "nitfix" AND subsystem CONTAINS "nitfix"' --style compact | tail -10
