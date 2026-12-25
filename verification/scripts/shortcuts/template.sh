#!/bin/bash
S=~/Library/Shortcuts/Shortcuts.sqlite
killall Shortcuts siriactionsd BackgroundShortcutRunner; sleep 1
echo '{"nf-awake":[{"action":"GetKeepAwake"}],"nf-set":[{"action":"SetKeepAwake","args":{"change":"on"}}]}' > /tmp/nitfix/spec.json
python3 /tmp/nitfix/scripts/shortcuts/make.py /tmp/nitfix/spec.json; killall siriactionsd; sleep 2
shortcuts list --show-identifiers
id=$(sqlite3 -readonly $S "select ZWORKFLOWID from ZSHORTCUT where ZNAME='nf-set'")
run() { echo "== $1"; perl -e 'alarm 25; exec @ARGV' shortcuts run "$1" --output-path /tmp/nitfix/o; echo "rc=$?"; cat /tmp/nitfix/o; echo; nitfixctl run keep-awake --args '{"state":"get"}'; }
run nf-awake; run nf-set; run nf-awake; run "$id"
screencapture -x "$OUT/template-1.png"
