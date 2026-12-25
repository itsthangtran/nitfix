# open-latest-screenshot from its hotkey, in all three places.
. /tmp/nitfix/scripts/media/lib.sh
dir=~/Desktop; defaults write com.apple.screencapture show-thumbnail -bool false
drive key 20 cmd shift; sleep 2; drive key 20 cmd shift; sleep 2
newest() { ls -t $dir/*.png | head -1; }
L=open-latest-screenshot
hotkey $L l; latest=$(newest)
check $L "returns the newest path" eq "$(nitfixctl run $L --args '{"open":false}')" "$latest"
panel() { windows nitfix | grep -q "$(basename "$latest" .png)"; }
nitfixctl set $L '{"open-in":"quick-look"}'; press 37
check $L "Quick Look opens" until_true 6 panel; sleep 1; shot latest-quick-look; windows nitfix; drive key 53; sleep 1
nitfixctl set $L '{"open-in":"markup"}'; press 37; sleep 5; shot latest-markup; echo ---; windows nitfix
osascript -e 'tell application "System Events" to get name of first process whose frontmost is true'
drive key 53; sleep 0.7; drive key 53; sleep 0.7
nitfixctl set $L '{"open-in":"app","app":"com.apple.Preview"}'; press 37
preview() { osascript -e 'tell application "System Events" to get name of windows of process "Preview"' 2>/dev/null | grep -q "$(basename "$latest" .png)"; }
check $L "a chosen app opens it" until_true 15 preview; shot latest-app; osascript -e 'tell application "Preview" to quit'
nitfixctl hotkey $L none
verdict $L
log show --last 4m --predicate 'process == "nitfix" AND subsystem CONTAINS "nitfix"' --style compact | tail -20
defaults delete com.apple.screencapture show-thumbnail; killall screencaptureui 2>/dev/null; rm -f $dir/*.png; rm -rf ~/Paste ~/Archive
exit $FAILED
