# toggle-sound-mute and sound-icon-by-mute.
. /tmp/nitfix/scripts/media/lib.sh
M=toggle-sound-mute; is_muted() { osascript -e 'output muted of (get volume settings)'; }
osascript -e 'set volume without output muted'; hotkey $M m
press 46; sleep 0.7; check $M "the hotkey mutes" eq "$(is_muted)" true; shot sound-muted; press 46; sleep 0.7; check $M "and unmutes" eq "$(is_muted)" false; shot sound-on
check $M "reports the state" eq "$(nitfixctl run $M --args '{"state":"get"}')" off; verdict $M
I=sound-icon-by-mute; bar() { osascript -l JavaScript "$HERE/axdump.js" MenuBarAgent 3 | grep menuextra; }
icon() { bar | grep -q menuextra.sound; }; no_icon() { ! icon; }
before=$(defaults -currentHost read com.apple.controlcenter Sound 2>/dev/null); echo "Sound setting before: '$before'"; bar
nitfixctl enable $I; sleep 2; check $I "not muted: no icon" no_icon
press 46; check $I "muted: the icon shows" until_true 6 icon; bar; shot sound-icon-muted
press 46; check $I "unmuted: it goes away" until_true 6 no_icon
nitfixctl set $I '{"show-when":"unmuted"}'; check $I "other option: shows while not muted" until_true 6 icon
press 46; check $I "other option: hides while muted" until_true 6 no_icon; press 46
nitfixctl disable $I; sleep 1; check $I "the setting is back" eq "$(defaults -currentHost read com.apple.controlcenter Sound 2>/dev/null)" "$before"; verdict $I
