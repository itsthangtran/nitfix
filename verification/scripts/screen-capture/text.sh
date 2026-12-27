# capture-text. The first recognition after a start of macOS loads its models for minutes.
. /tmp/nitfix/scripts/media/lib.sh
T=capture-text; show_sample x; hotkey $T t
echo none | pbcopy; press 17; sleep 1; drive key 53; sleep 1; check $T "Escape keeps the clipboard" clip_is none
press 17; select_sample; start=$SECONDS
check $T "the text is copied" until_true 225 clip_has "Nitfix reads 4217"; echo "  after $((SECONDS - start)) s"; sleep 0.3; shot capture-text
until_true 5 allow_agent  # on a fresh VM macOS asks about the first capture, on top of the sample
echo none | pbcopy; tray "Copy text from the screen" >/dev/null; select_sample; check $T "started from the menu" until_true 30 clip_has "Nitfix reads 4217"
nitfixctl disable $T; press 17; sleep 1.5; check $T "off: the shortcut does nothing" eq "$(pgrep -x screencapture)" ""; verdict $T; killall Preview; log_tail; exit $FAILED
