# scan-code-screen and pick-color.
. /tmp/nitfix/scripts/media/lib.sh
url='https://example.com/?q=nitfix'; show_sample "$url"; cp /tmp/sample.png "$OUT/sample.png"
hotkey scan-code-screen q; hotkey pick-color c; shot sample-window

S=scan-code-screen
echo old | pbcopy; press 12; sleep 1; drive key 53; sleep 1; check $S "Escape keeps the clipboard" clip_is old
press 12; select_sample; check $S "the code is copied" until_true 60 clip_has "$url"; shot scan-screen
check $S "exactly the code" clip_is "$url"
echo old | pbcopy; tray "Scan a code on the screen" >/dev/null; select_sample; check $S "started from the menu" until_true 20 clip_is "$url"
echo old | pbcopy; nitfixctl disable $S; press 12; sleep 1.5; check $S "off: the shortcut does nothing" eq "$(pgrep -x screencapture)" ""; verdict $S

K=pick-color
start() { press 8; }
pick() { # The square is at 620..760, 260..360 of an 800 by 400 picture below the toolbar.
  echo none | pbcopy; start; sleep 1.2
  drive move $((left + width * 69 / 80)) $((top + height - 90)); sleep 0.4; drive click $((left + width * 69 / 80)) $((top + height - 90)); sleep 1
}
nitfixctl set $K '{}'; pick; check $K "Hex without any setup" clip_is "#336699"
nitfixctl set $K '{"format":"rgb"}'; pick; check $K rgb clip_is "rgb(51, 102, 153)"
nitfixctl set $K '{"format":"oklch"}'; pick; check $K oklch clip_has "oklch(50"
nitfixctl set $K '{}'; echo none | pbcopy; press 8; sleep 1; shot color-loupe; drive key 53; sleep 1; check $K "Escape keeps the clipboard" clip_is none
start() { tray "Pick a color" >/dev/null; }; pick; check $K "started from the menu" clip_is "#336699"
nitfixctl disable $K; start() { press 8; }; pick; check $K "off: the shortcut does nothing" clip_is none; verdict $K

killall Preview; log_tail 20; exit $FAILED
