# screenshot-copy.
. /tmp/nitfix/scripts/media/lib.sh
dir=~/Desktop; rm -rf ~/Paste; mkdir -p ~/Paste
defaults write com.apple.screencapture show-thumbnail -bool false
newest() { ls -t $dir/*.png 2>/dev/null | head -1; }
more_than() { [ "$(ls $dir/*.png 2>/dev/null | wc -l)" -gt "$1" ]; }
take() { local n; n=$(ls $dir/*.png 2>/dev/null | wc -l); drive key 20 cmd shift; until_true 8 more_than "$n"; sleep 0.7; }
osascript -e 'tell application "Finder" to close every window' -e 'tell application "Finder" to activate'

C=screenshot-copy
echo before | pbcopy; take; sleep 1; check $C "off: clipboard untouched" clip_is before
nitfixctl enable $C; sleep 1; take
copied() { osascript -e 'clipboard info' | grep -q PNGf; }
check $C "on: an image is copied" until_true 6 copied; osascript -e 'clipboard info'
check $C "the copied bytes are the file" eq "$(osascript -e 'clipboard info' | sed -E 's/.*PNGf[^0-9]*([0-9]+).*/\1/')" "$(stat -f %z "$(newest)")"
open ~/Paste; sleep 1.5; drive key 9 cmd
pasted() { [ -n "$(ls ~/Paste)" ]; }
check $C "pastes as a file in Finder" until_true 6 pasted; ls ~/Paste
count=$(pbcount); mv "$(newest)" "$dir/My name.png"; sleep 2; check $C "a rename copies nothing" eq "$(pbcount)" "$count"
# Nitfix reads the settings again within 3 seconds.
defaults write com.apple.screencapture name Custom; sleep 4; take; sleep 1.5
check $C "a custom name works" [ "$(pbcount)" -gt "$count" ]; ls $dir; defaults delete com.apple.screencapture name; count=$(pbcount)
sips -s format png "$(newest)" --out /tmp/plain.png >/dev/null; xattr -c /tmp/plain.png; cp /tmp/plain.png $dir/photo.png; sleep 2
check $C "another picture is not copied" eq "$(pbcount)" "$count"
nitfixctl disable $C; count=$(pbcount); take; sleep 1.5; check $C "off again: nothing copied" eq "$(pbcount)" "$count"
nitfixctl enable $C; quit_nitfix; count=$(pbcount); take; sleep 1.5; check $C "Nitfix quit: nothing copied" eq "$(pbcount)" "$count"
start_nitfix; check $C "older screenshots are not copied at launch" eq "$(pbcount)" "$count"; take; sleep 1.5; check $C "started again: the next one is" [ "$(pbcount)" -gt "$count" ]
osascript -e 'tell application "Finder" to close every window'
verdict $C

log_tail 20
defaults delete com.apple.screencapture show-thumbnail; killall screencaptureui 2>/dev/null; rm -f $dir/*.png; rm -rf ~/Paste
exit $FAILED
