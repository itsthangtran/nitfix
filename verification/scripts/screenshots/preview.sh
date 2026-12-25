# Thumbnail and preview window: screenshot-auto-preview, screenshot-markup-tools.
. /tmp/nitfix/scripts/media/lib.sh
take() { drive key 20 cmd shift; }
opened() { axdump screencaptureui 4 | grep -q '^ *AXButton||done'; }
buttons() { axdump screencaptureui 4 | grep -c '^ *AX[A-Za-z]*Button\|^ *AXCheckBox'; }
close_preview() { click_on screencaptureui '^ *AXButton||done'; until_true 6 not_open; }
not_open() { ! opened; }
thumb() { axdump screencaptureui 2 | grep -q '^  AXButton'; }
quiet() { until_true 9 no_ui; killall screencaptureui 2>/dev/null; sleep 1; }
no_ui() { ! axdump screencaptureui 1 | grep -q AXWindow; }

killall screencaptureui 2>/dev/null; rm -f ~/Desktop/*.png; sleep 1
A=screenshot-auto-preview
take; check $A "off: thumbnail shows" until_true 5 thumb; sleep 2; check $A "off: no preview opens" not_open; quiet
nitfixctl enable $A
take; check $A "on: preview opens by itself" until_true 6 opened; sleep 0.5; shot auto-preview; close_preview; quiet
check $A "on: the file is saved" [ "$(ls ~/Desktop/*.png | wc -l)" -ge 2 ]
defaults write com.apple.screencapture target-screenshot clipboard
take; sleep 4; check $A "on: a clipboard capture opens nothing" not_open
defaults write com.apple.screencapture target-screenshot file; quiet
nitfixctl disable $A
take; until_true 5 thumb; sleep 2; check $A "off again: no preview opens" not_open; quiet
defaults write com.apple.screencapture show-thumbnail -bool false; nitfixctl enable $A; sleep 1
check $A "turns the thumbnail on" eq "$(defaults read com.apple.screencapture show-thumbnail)" 1
nitfixctl disable $A; sleep 1
check $A "puts the thumbnail setting back" eq "$(defaults read com.apple.screencapture show-thumbnail)" 0
defaults delete com.apple.screencapture show-thumbnail; killall screencaptureui 2>/dev/null
verdict $A

M=screenshot-markup-tools
open_by_click() { take; until_true 6 thumb; sleep 0.6; click_on screencaptureui '^  AXButton'; until_true 6 opened; sleep 1.5; }
open_by_click; before=$(buttons); shot markup-off; close_preview; quiet
nitfixctl enable $M; sleep 1
open_by_click; during=$(buttons); shot markup-on; axdump screencaptureui 4 | grep -v AXTextArea | cut -c1-110; sleep 1
check $M "stays open" eq "$(buttons)" "$during"; close_preview; quiet
echo "  buttons: off $before, on $during"
check $M "tools show" [ "$during" -gt "$((before + 3))" ]
nitfixctl disable $M; sleep 1
open_by_click; check $M "off again: no tools" eq "$(buttons)" "$before"; close_preview; quiet
verdict $M
rm -f ~/Desktop/Screenshot*
exit $FAILED
