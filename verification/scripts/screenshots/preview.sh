# screenshot-auto-preview: the thumbnail opens by itself, with the markup tools showing.
. /tmp/nitfix/scripts/media/lib.sh
A=screenshot-auto-preview
take() { drive key 20 cmd shift; }
opened() { axdump screencaptureui 4 | grep -q '^ *AXButton||done'; }; not_open() { ! opened; }
tools() { axdump screencaptureui 4 | grep -q '|Sketch|'; }; no_tools() { ! tools; }
close_preview() { click_on screencaptureui '^ *AXButton||done'; until_true 6 not_open; }
thumb() { axdump screencaptureui 2 | grep -q '^  AXButton'; }
no_ui() { ! axdump screencaptureui 1 | grep -q AXWindow; }
quiet() { until_true 9 no_ui; killall screencaptureui 2>/dev/null; sleep 1; }
files() { ls ~/Desktop/*.png 2>/dev/null | wc -l | tr -d ' '; }
plain() { # plain <when>: what macOS does by itself.
  take; check $A "$1: the thumbnail shows" until_true 5 thumb; sleep 2; check $A "$1: no preview opens by itself" not_open
  click_on screencaptureui '^  AXButton'; check $A "$1: a click opens the preview" until_true 6 opened; sleep 2; check $A "$1: without the tools" no_tools
  shot "preview-$2"; close_preview; quiet
}

plain "off" off
nitfixctl enable $A; before=$(files)
for turn in first second; do
  take; check $A "$turn: the preview opens by itself" until_true 6 opened; check $A "$turn: the markup tools show" until_true 6 tools
  sleep 2; check $A "$turn: and stay" tools; shot "preview-$turn"; close_preview
  # The second one comes from the same screenshot tool, still running.
  [ $turn = second ] || sleep 1
done
quiet; check $A "both files are saved" eq "$(files)" $((before + 2))
defaults write com.apple.screencapture target-screenshot clipboard
take; sleep 4; check $A "a clipboard capture opens nothing" not_open
defaults delete com.apple.screencapture target-screenshot; quiet
nitfixctl disable $A; plain "off again" off-again

setting() { defaults read com.apple.screencapture show-thumbnail; }
defaults write com.apple.screencapture show-thumbnail -bool false; nitfixctl enable $A; sleep 1
check $A "turns the thumbnail on" eq "$(setting)" 1
nitfixctl disable $A; sleep 1; check $A "off: puts it back" eq "$(setting)" 0
nitfixctl enable $A; sleep 1; quit_nitfix; check $A "quit: puts it back" eq "$(setting)" 0
start_nitfix; check $A "started again: on" eq "$(setting)" 1
crash_nitfix; nitfixctl disable $A; sleep 1; check $A "off after a crash: puts it back" eq "$(setting)" 0
nitfixctl enable $A; sleep 1; crash_nitfix; quit_nitfix; check $A "quit after a crash: puts it back" eq "$(setting)" 0
defaults delete com.apple.screencapture show-thumbnail; killall screencaptureui 2>/dev/null; rm -f ~/Desktop/*.png
verdict $A; log_tail; exit $FAILED
