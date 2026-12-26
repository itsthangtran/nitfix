# capture-text. The first recognition after a start of macOS loads its models for minutes.
. /tmp/nitfix/scripts/media/lib.sh
T=capture-text; show_sample x; hotkey $T t
echo none | pbcopy; press 17; sleep 1; drive key 53; sleep 1; check $T "Escape keeps the clipboard" clip_is none
press 17; select_sample; start=$SECONDS
check $T "the text is copied" until_true 225 clip_has "Nitfix reads 4217"; echo "  after $((SECONDS - start)) s"; sleep 0.3; shot capture-text
nitfixctl hotkey $T none; verdict $T; killall Preview; log_tail; exit $FAILED
