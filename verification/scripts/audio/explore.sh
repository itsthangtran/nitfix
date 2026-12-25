. /tmp/nitfix/scripts/media/lib.sh
osascript -e 'get volume settings' -e 'set volume output volume 70' -e 'get volume settings'; system_profiler SPAudioDataType
hotkey toggle-sound-mute m; press 46; sleep 1; osascript -e 'get volume settings'; shot sound-muted; press 46; sleep 1; osascript -e 'get volume settings'
defaults -currentHost read com.apple.controlcenter
osascript -l JavaScript $HERE/axdump.js ControlCenter 2 | cut -c1-160; axdump MenuBarAgent 2 | cut -c1-160 | head -20
defaults -currentHost write com.apple.controlcenter Sound -int 18; sleep 2; shot sound-icon; axdump ControlCenter 2 | grep -i sound
click_on ControlCenter menuextra.sound; sleep 1.5; shot sound-menu; axdump ControlCenter 7 | cut -c1-150 | head -50; drive key 53
defaults -currentHost delete com.apple.controlcenter Sound; sleep 2; axdump ControlCenter 2 | grep -i sound
cp /tmp/nitfix/scripts/audio/tone.mov ~/Desktop/
osascript -e 'tell application "Finder"' -e activate -e 'reveal (POSIX file "/Users/admin/Desktop/tone.mov")' -e end; sleep 2; drive key 49; sleep 3; shot quicklook-off
axdump Finder 14 | grep -iv "AXRow\|AXCell\|AXStaticText|\|AXMenu" | cut -c1-160 | head -70
drive key 53; sleep 1; nitfixctl enable quicklook-mute; drive key 49; sleep 4; shot quicklook-on; axdump Finder 14 | grep -i mute
drive key 53; nitfixctl disable quicklook-mute; rm ~/Desktop/tone.mov
drive media 16; sleep 6; ps ax -o pid,comm | grep -i "music\|podcast"; shot music
log show --last 2m --predicate 'process == "nitfix" AND subsystem CONTAINS "nitfix"' --style compact | tail -20
