#!/bin/bash
. "$(dirname "$0")/lib.sh"
fresh; nitfixctl enable invert-finder-selection; sleep 1
for v in list icon column; do window "$W" "$v view"; pick "$W/a.txt"; echo "$v before [$(picked)] focus $(focus)"; key 34 t; for i in 1 2 3; do echo "after [$(picked)]"; done; shot "probe-$v"; done
window "$W"; pick "$W/a.txt"; nitfixctl run invert-finder-selection; sleep 1; echo "run: [$(picked)]"
nitfixctl disable invert-finder-selection
window "$W"; pick "$W/a.txt"; key 34 t; echo "off: [$(picked)]"
log show --last 1m --predicate 'process == "nitfix"' --style compact 2>/dev/null | grep -i 'invert\|finder' | grep -v linkd | tail -5 | cut -c1-250
finish
