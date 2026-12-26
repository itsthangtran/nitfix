#!/bin/bash
# In a disposable VM only: a test copy removes itself at its deadline, without anyone calling uninstall.
#   tools/host.sh stage ~/.cache/nitfix-vm/nitfix-a/stage
#   tools/vm.sh exec a bash "/Volumes/My Shared Files/repo/verification/scripts/macbook/expire.sh"
set -u
[ "$(sysctl -n kern.hv_vmm_present)" = 1 ] || { echo "expire.sh: not a VM" >&2; exit 1; }
STAGE="/Volumes/My Shared Files/exchange/stage" COPY=$HOME/.cache/nitfix-host HOST=$HOME/.cache/nitfix-host/tools/host.sh
failed=0
check() { local what=$1; shift; if "$@"; then echo "  ok   $what"; else echo "  BAD  $what"; failed=1; fi; }
not() { ! "$@"; }
job() { launchctl list | grep -q nitfix.expire; }
left() { # Everything a test copy leaves on a Mac.
  ls -d ~/Applications/Nitfix.app ~/Library/Application\ Support/Nitfix ~/.cache/nitfix-run/host-install ~/.cache/nitfix-run/harness ~/Library/LaunchAgents/*nitfix* 2>/dev/null
  pgrep -lx nitfix; ! job || echo "launchd job"
}
clean() { [ -z "$(left)" ] || { left; false; }; }
hidden() { defaults read com.apple.finder AppleShowAllFiles 2>/dev/null || echo unset; }

pkill -x nitfix; sleep 2
sudo rm -rf /Applications/Nitfix.app ~/Library/Application\ Support/Nitfix
mkdir -p ~/.cache; rm -rf "$COPY"; ditto "$STAGE" "$COPY"
before=$(hidden)
NITFIX_TEST_SECONDS=90 "$HOST" test-install; check "the test copy starts" pgrep -x nitfix
"$HOST" ctl enable show-hidden-files; sleep 2
check "a feature changed a macOS setting" [ "$(hidden)" != "$before" ]
check "the removal is armed" job
sleep 40; check "it stays before its deadline" pgrep -x nitfix
for _ in $(seq 24); do sleep 5; [ -d "$COPY" ] || break; done; sleep 3
check "after the deadline nothing is left" clean
check "the scripts are gone too" not [ -d "$COPY" ]
check "the macOS setting is back" [ "$(hidden)" = "$before" ]

ditto "$STAGE" "$COPY"; "$HOST" test-install >/dev/null; check "it installs again" pgrep -x nitfix
"$HOST" uninstall; check "uninstall by hand leaves nothing" clean
exit $failed
