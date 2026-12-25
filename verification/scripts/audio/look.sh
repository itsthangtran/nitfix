. /tmp/nitfix/scripts/media/lib.sh
cp /tmp/nitfix/scripts/audio/tone.mov ~/Desktop/tone.mov; drive move 60 700
osascript -e 'tell application "Finder"' -e activate -e 'reveal (POSIX file "/Users/admin/Desktop/tone.mov")' -e end >/dev/null; sleep 1.5
look() { for i in 1 2 3 4 5 6 7 8 9 10; do echo "$1 $i: $(axdump Finder 6 | grep -i mute)"; sleep 0.3; done; }
drive key 49; look off; drive move 500 350; sleep 0.5; drive move 505 355; look pointer; drive key 49; drive move 60 700; sleep 1
nitfixctl enable quicklook-mute; sleep 1; drive key 49; look on; drive move 500 350; sleep 0.5; drive move 505 355; look on-pointer; shot ql-pointer; drive key 49
nitfixctl disable quicklook-mute; rm ~/Desktop/tone.mov
log show --last 1m --predicate 'process == "nitfix" OR process == "tccd"' --style compact | grep -i "AudioCapture\|Quick" | tail -8 | cut -c1-300
