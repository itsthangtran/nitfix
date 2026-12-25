# New files: screenshot-pointer, screenshot-copy.
. /tmp/nitfix/scripts/media/lib.sh
dir=~/Desktop; rm -f $dir/*.png; rm -rf ~/Paste ~/Archive; mkdir -p ~/Paste ~/Archive
defaults write com.apple.screencapture show-thumbnail -bool false
newest() { ls -t $dir/*.png 2>/dev/null | head -1; }
more_than() { [ "$(ls $dir/*.png 2>/dev/null | wc -l)" -gt "$1" ]; }
take() { local n; n=$(ls $dir/*.png 2>/dev/null | wc -l); drive key 20 cmd shift; until_true 8 more_than "$n"; sleep 0.7; }
osascript -e 'tell application "Finder" to close every window' -e 'tell application "Finder" to activate'

P=screenshot-pointer
crop() { sips -s format bmp --cropToHeightWidth 60 60 --cropOffset 400 480 "$1" --out "$2" >/dev/null; }
seen() { # Whether the pointer changes the picture where it rests.
  drive move 60 700; sleep 0.3; take; crop "$(newest)" /tmp/away.bmp; cp "$(newest)" "$OUT/pointer-$1-away.png"
  drive move 500 420; sleep 0.3; take; crop "$(newest)" /tmp/here.bmp; cp "$(newest)" "$OUT/pointer-$1-here.png"
  ! cmp -s /tmp/away.bmp /tmp/here.bmp
}
unseen() { ! seen "$1"; }
check $P "off: not in the picture" unseen off
nitfixctl enable $P; sleep 1; check $P "on: in the picture" seen on
nitfixctl disable $P; sleep 1; check $P "off again: not in the picture" unseen again
check $P "setting removed" [ -z "$(defaults read com.apple.screencapture showsCursor 2>/dev/null)" ]
verdict $P

C=screenshot-copy
echo before | pbcopy; take; sleep 1; check $C "off: clipboard untouched" eq "$(pbpaste)" before
nitfixctl enable $C; sleep 1; take
copied() { osascript -e 'clipboard info' | grep -q PNGf; }
check $C "on: an image is copied" until_true 6 copied; osascript -e 'clipboard info'
check $C "the copied bytes are the file" eq "$(osascript -e 'clipboard info' | sed -E 's/.*PNGf[^0-9]*([0-9]+).*/\1/')" "$(stat -f %z "$(newest)")"
open ~/Paste; sleep 1.5; drive key 9 cmd
pasted() { [ -n "$(ls ~/Paste)" ]; }
check $C "pastes as a file in Finder" until_true 6 pasted; ls ~/Paste
count=$(pbcount); mv "$(newest)" "$dir/My name.png"; sleep 2; check $C "a rename copies nothing" eq "$(pbcount)" "$count"
defaults write com.apple.screencapture name Custom; sleep 1; take; sleep 1.5
check $C "a custom name works" [ "$(pbcount)" -gt "$count" ]; ls $dir; defaults delete com.apple.screencapture name
cp /System/Library/CoreServices/DefaultDesktop.heic /tmp/x.heic 2>/dev/null; count=$(pbcount)
sips -s format png "$(newest)" --out /tmp/plain.png >/dev/null; xattr -c /tmp/plain.png; cp /tmp/plain.png $dir/photo.png; sleep 2
check $C "another picture is not copied" eq "$(pbcount)" "$count"
nitfixctl disable $C; count=$(pbcount); take; sleep 1.5; check $C "off again: nothing copied" eq "$(pbcount)" "$count"
osascript -e 'tell application "Finder" to close every window'
verdict $C

log show --last 4m --predicate 'process == "nitfix" AND subsystem CONTAINS "nitfix"' --style compact | tail -20
defaults delete com.apple.screencapture show-thumbnail; killall screencaptureui 2>/dev/null; rm -f $dir/*.png; rm -rf ~/Paste ~/Archive
exit $FAILED
