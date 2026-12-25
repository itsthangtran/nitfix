# capture-text, scan-code-screen, scan-code-clipboard, pick-color, and a look at capture-translate.
. /tmp/nitfix/scripts/media/lib.sh
pic=/tmp/sample.png; url='https://example.com/?q=nitfix'
osascript -l JavaScript /tmp/nitfix/scripts/screen-capture/sample.js $pic "$url"; cp $pic "$OUT/sample.png"
open -a Preview $pic; sleep 4
read -r x y w h <<<"$(osascript -e 'tell application "System Events" to tell process "Preview" to get {position, size} of window 1' | tr -d ,)"
echo "Preview window: $x $y $w $h"
hotkey capture-text t; hotkey scan-code-screen q; hotkey scan-code-clipboard b; hotkey pick-color c; hotkey capture-translate r
shot sample-window
select_all() { sleep 1.2; drive drag $((x + 8)) $((y + 60)) $((x + w - 8)) $((y + h - 8)); }
clip() { pbpaste | grep -qF -- "$1"; }

S=scan-code-screen
echo old | pbcopy; press 12; sleep 1; drive key 53; sleep 1; check $S "Escape keeps the clipboard" eq "$(pbpaste)" old
press 12; select_all; check $S "the code is copied" until_true 60 clip "$url"; shot scan-screen; pbpaste; echo
check $S "exactly the code" eq "$(pbpaste)" "$url"; verdict $S

B=scan-code-clipboard
osascript -e "set the clipboard to (read (POSIX file \"$pic\") as «class PNGf»)"; press 11
check $B "a copied image is read" until_true 30 clip "$url"
osascript -e "tell application \"Finder\" to set the clipboard to (POSIX file \"$pic\")"; press 11
check $B "a copied file is read" until_true 30 clip "$url"
echo none | pbcopy; press 11; sleep 1; shot scan-clipboard-none; check $B "no image keeps the clipboard" eq "$(pbpaste)" none; verdict $B

K=pick-color
at() { drive move $1 $2; sleep 0.4; drive click $1 $2; }
for format in hex rgb oklch; do
  nitfixctl set $K "{\"format\":\"$format\"}"; echo none | pbcopy; press 8; sleep 1.2
  # The square is at 620..760, 260..360 of an 800 by 400 picture below the toolbar.
  at $((x + w * 69 / 80)) $((y + h - 90)); sleep 1; echo "  $format: $(pbpaste)"; eval "got_$format=\$(pbpaste)"
done
check $K hex eq "$got_hex" "#336699"; check $K rgb eq "$got_rgb" "rgb(51, 102, 153)"
check $K oklch eq "$(echo "$got_oklch" | cut -c1-9)" "oklch(50%"
echo none | pbcopy; press 8; sleep 1; shot color-loupe; drive key 53; sleep 1; check $K "Escape keeps the clipboard" eq "$(pbpaste)" none; verdict $K

T=capture-text
echo none | pbcopy; press 17; select_all; check $T "the text is copied" until_true 110 clip "Nitfix reads 4217"; shot capture-text; pbpaste; echo; verdict $T
press 15; select_all; sleep 3; shot translate; axdump nitfix 5 | cut -c1-140 | head
osascript -e 'tell application "Preview" to quit'
log show --last 4m --predicate 'process == "nitfix" AND subsystem CONTAINS "nitfix"' --style compact | tail -20
exit $FAILED
