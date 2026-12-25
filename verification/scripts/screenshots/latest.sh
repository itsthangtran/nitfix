# open-latest-screenshot from its hotkey, in all three places.
. /tmp/nitfix/scripts/media/lib.sh
dir=~/Desktop; defaults write com.apple.screencapture show-thumbnail -bool false; sleep 0.5
drive key 20 cmd shift; sleep 2; drive key 20 cmd shift; sleep 2.5
L=open-latest-screenshot; latest=$(ls -t $dir/*.png | head -1); name=$(basename "$latest" .png)
hotkey $L l
check $L "returns the newest path" eq "$(nitfixctl run $L --args '{"open":false}')" "$latest"
panel() { windows nitfix | grep -q "Quick Look"; }
gone() { ! panel; }
check $L "no panel before" gone
nitfixctl set $L '{"open-in":"quick-look"}'; press 37
check $L "Quick Look opens" until_true 6 panel; sleep 1.5; shot latest-quick-look
drive key 53; check $L "Escape closes it" until_true 4 gone
nitfixctl set $L '{"open-in":"markup"}'; press 37; until_true 6 panel
tools() { axdump nitfix 3 | grep -q '|Sketch|'; }
check $L "the markup tools open" until_true 10 tools; sleep 1; shot latest-markup; echo ---
drive key 53; sleep 1; drive key 53; sleep 1; panel && nitfixctl ping; shot latest-closed
nitfixctl set $L '{"open-in":"app","app":"com.apple.Preview"}'; press 37
preview() { windows Preview | grep -qF "$name"; }
check $L "a chosen app opens it" until_true 15 preview; shot latest-app; killall Preview
nitfixctl hotkey $L none; verdict $L
defaults delete com.apple.screencapture show-thumbnail; rm -f $dir/*.png
