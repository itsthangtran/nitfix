# sound-menu-inputs: a plain click on the Sound icon.
. /tmp/nitfix/scripts/media/lib.sh
S=sound-menu-inputs; defaults -currentHost write com.apple.controlcenter Sound -int 18; sleep 2
menu() { osascript -l JavaScript "$HERE/axdump.js" ControlCenter 7 | cut -c1-140; }
click_on MenuBarAgent menuextra.sound; sleep 1.5; shot sound-menu-plain; menu > /tmp/plain; cat /tmp/plain; drive key 53; sleep 1
click_on MenuBarAgent menuextra.sound optclick; sleep 1.5; shot sound-menu-option; menu > /tmp/option; echo ---; diff /tmp/plain /tmp/option; drive key 53; sleep 1
nitfixctl enable $S; sleep 3; click_on MenuBarAgent menuextra.sound; sleep 1.5; shot sound-menu-on; menu > /tmp/on; echo ---; diff /tmp/option /tmp/on && echo same as option; drive key 53
nitfixctl disable $S; defaults -currentHost delete com.apple.controlcenter Sound
