# block-music-launch: posted media keys, and Music opened by hand.
. /tmp/nitfix/scripts/media/lib.sh
B=block-music-launch
running() { pgrep -x Music >/dev/null; }; stopped() { ! running; }
stop() { killall Music 2>/dev/null; until_true 8 stopped; sleep 1; }
nitfixctl disable $B; stop
drive media 16; check $B "off: the play key opens Music" until_true 12 running; sleep 3; shot music-first; stop; sleep 11
nitfixctl enable $B; sleep 1
drive media 16; until_true 8 running && echo "  Music started"; check $B "on: Music quits again" until_true 8 stopped; sleep 4; check $B "on: and stays closed" stopped
# A click after the key is what a person does before opening Music.
sleep 2; drive media 16; until_true 8 running; until_true 8 stopped; sleep 1; drive click 700 400; open -a Music
check $B "on: opening it by hand right after the key works" until_true 10 running; sleep 5; check $B "on: and it stays open" running; stop
nitfixctl disable $B; sleep 11; drive media 16; check $B "off again: the play key opens Music" until_true 12 running; sleep 4; check $B "and it stays open" running
nitfixctl enable $B; sleep 1; quit_nitfix; stop; sleep 11; drive media 16; check $B "Nitfix quit: the play key opens Music" until_true 12 running; sleep 4; check $B "and Music stays" running
stop; start_nitfix; sleep 10; drive media 16; until_true 8 running; check $B "started again: Music quits" until_true 8 stopped
stop; verdict $B; log_tail; exit $FAILED
