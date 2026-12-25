#!/bin/bash
# guest.sh <area/script.py> [args]: prepares the driver inside a leased VM and runs one script.
here=$(cd "$(dirname "$0")/.." && pwd)
# A lease killed on the host leaves its script running here, where it would fight this one.
for pid in $(pgrep -f /tmp/nitfix/scripts/); do [ "$pid" = $$ ] || [ "$pid" = $PPID ] || kill "$pid" 2>/dev/null; done
mkdir -p ~/v
if ! cmp -s "$here/lib/ui.swift" ~/v/ui.swift || [ ! -x ~/v/ui ]; then
  swiftc -swift-version 5 -suppress-warnings -o ~/v/ui "$here/lib/ui.swift" && cp "$here/lib/ui.swift" ~/v/ui.swift || exit 1
fi
script=$1
shift
PYTHONPATH="$here/lib" PYTHONDONTWRITEBYTECODE=1 LANG=en_US.UTF-8 exec python3 "$here/$script" "$@"
