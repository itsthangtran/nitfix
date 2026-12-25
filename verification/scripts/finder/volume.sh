#!/bin/bash
# Move and copy to another volume, with a disk image as that volume.
. "$(dirname "$0")/lib.sh"
D=/tmp/nitfix-volume.dmg V=/Volumes/NitfixTest
rm -f $D; hdiutil create -quiet -size 20m -fs APFS -volname NitfixTest $D && hdiutil attach -quiet -nobrowse $D
trap 'hdiutil detach -quiet -force $V; rm -rf $D "$HOME/.Trash/nitfix-moved.txt" "$HOME/.Trash/NitfixPack.app"' EXIT
fresh; echo old >"$V/nitfix-moved.txt"; echo new >"$W/nitfix-moved.txt"; mkdir -p "$W/NitfixPack.app/Contents"; ln -s ../x "$W/NitfixPack.app/Contents/link"
s=copy-selection-to; window "$W"; pick "$W/nitfix-moved.txt"; nitfixctl run $s --args "{\"destination\":\"$V\"}"; sleep 2
is $s "copy arrives on the other volume, numbered" "old new" "$(cat "$V/nitfix-moved.txt") $(cat "$V/nitfix-moved 2.txt")"; is $s "original stays" new "$(cat "$W/nitfix-moved.txt")"
s=move-selection-to; pick "$W/nitfix-moved.txt" "$W/NitfixPack.app"; nitfixctl run $s --args "{\"destination\":\"$V\"}"; sleep 3
is $s "move arrives on the other volume" "new ../x" "$(cat "$V/nitfix-moved 3.txt") $(readlink "$V/NitfixPack.app/Contents/link")"
is $s "originals left the folder" "no no" "$([ -e "$W/nitfix-moved.txt" ] && echo yes || echo no) $([ -e "$W/NitfixPack.app" ] && echo yes || echo no)"
is $s "originals are in the Trash" "new yes" "$(cat "$HOME/.Trash/nitfix-moved.txt") $([ -d "$HOME/.Trash/NitfixPack.app" ] && echo yes)"
finish
