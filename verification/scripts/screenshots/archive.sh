# screenshot-archive with the guest clock moved 31 days on. The clock is set back at the end.
. /tmp/nitfix/scripts/media/lib.sh
R=screenshot-archive; dir=~/Desktop; rm -f $dir/*.png; rm -rf ~/Archive; mkdir -p ~/Archive
defaults write com.apple.screencapture show-thumbnail -bool false
drive key 20 cmd shift; sleep 2; shot_file=$(basename "$(ls $dir/*.png | head -1)"); echo "real screenshot: $shot_file"
sips -s format png "$dir/$shot_file" --out /tmp/plain.png >/dev/null; xattr -c /tmp/plain.png
for name in "Shottr one.png" "CleanShot two.png" photo.png "SCR-keep.png"; do cp /tmp/plain.png "$dir/$name"; done
osascript -l JavaScript -e "ObjC.import('Foundation'); \$.NSURL.fileURLWithPath('$dir/SCR-keep.png').setResourceValueForKeyError(\$(['Nitfix Ignore']), \$.NSURLTagNamesKey, null)"
echo taken > "$HOME/Archive/Shottr one.png"
nitfixctl set $R "{\"folder\":\"$HOME/Archive\",\"days\":30}"; nitfixctl enable $R; sleep 6
check $R "new files stay" eq "$(ls $dir/*.png | wc -l | tr -d ' ')" 5
nitfixctl disable $R
start=$(date +%s); sudo systemsetup -setusingnetworktime off >/dev/null 2>&1
sudo date -r $((start + 31 * 86400)) +%m%d%H%M%Y.%S | xargs sudo date >/dev/null; date
sleep 5; check $R "off: old files stay" [ -f "$dir/$shot_file" ]
nitfixctl enable $R
moved() { [ ! -f "$dir/$shot_file" ] && [ ! -f "$dir/CleanShot two.png" ]; }
check $R "old screenshots move" until_true 10 moved; sleep 1; ls $dir ~/Archive
check $R "it is in the archive" [ -f "$HOME/Archive/$shot_file" ]
check $R "a taken name is kept" eq "$(cat "$HOME/Archive/Shottr one.png")" taken
check $R "and the other gets a number" [ -f "$HOME/Archive/Shottr one 2.png" ]
check $R "the tagged file stays" [ -f "$dir/SCR-keep.png" ]
check $R "another picture stays" [ -f "$dir/photo.png" ]
nitfixctl disable $R
sudo date -r $((start + 40)) +%m%d%H%M%Y.%S | xargs sudo date >/dev/null; sudo systemsetup -setusingnetworktime on >/dev/null 2>&1; date
defaults delete com.apple.screencapture show-thumbnail; rm -f $dir/*.png; rm -rf ~/Archive
verdict $R; exit $FAILED
