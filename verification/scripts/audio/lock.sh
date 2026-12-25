# Locks and unlocks the guest: volume-limit-wake and the lock part of auto-clear-clipboard.
. /tmp/nitfix/scripts/media/lib.sh
V=volume-limit-wake; A=auto-clear-clipboard
sysadminctl -screenLock immediate -password admin 2>/dev/null
volume() { osascript -e 'output volume of (get volume settings)'; }
locked() { [ "$(drive locked)" = 1 ]; }; unlocked() { ! locked; }
lock() { drive key 12 cmd ctrl; until_true 10 locked; }
unlock() { caffeinate -u -t 5 & sleep 2; for try in 1 2 3; do drive click 512 600; sleep 1; for code in 0 2 46 34 45 36; do drive key $code; sleep 0.1; done; until_true 6 unlocked && return; done; return 1; }
round() { osascript -e "set volume output volume $1"; [ -z "${2:-}" ] || osascript -e "set volume with output muted"; echo secret | pbcopy; sleep 1; lock || return 1; sleep 1.5; clip=$(pbpaste); unlock || return 1; sleep 3.5; }
round 80; check $V "the guest locks and unlocks" unlocked
check $V "off: the volume stays" eq "$(volume)" 80; check $A "off: locking keeps the clipboard" eq "$clip" secret
nitfixctl enable $A; nitfixctl set $V '{"max-volume":40}'; nitfixctl enable $V
round 80; check $V "on: lowered to the limit" eq "$(volume)" 40; check $A "on: locking clears the clipboard" eq "$clip" ""
round 20; check $V "on: never raised" eq "$(volume)" 20
round 80 muted; check $V "a muted Mac stays muted" eq "$(osascript -e 'output muted of (get volume settings)')" true
osascript -e 'set volume without output muted'; nitfixctl disable $V; nitfixctl disable $A
round 80; check $V "off again: the volume stays" eq "$(volume)" 80; check $A "off again: locking keeps the clipboard" eq "$clip" secret
osascript -e 'set volume output volume 70'; verdict $V; verdict $A; locked && echo "LANE LOCKED"; drive locked
