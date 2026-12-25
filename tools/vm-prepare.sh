#!/bin/bash
# Runs inside the golden VM. SIP is off there, so TCC rows can be written directly.
# Permission prompts are therefore proven on a real Mac, never here.
set -euo pipefail
bundle=$1
# macOS 27.3 keeps the per-user database in a protected container, so ask tccd where it is.
dbs() { sudo lsof -c tccd -Fn 2>/dev/null | sed -n 's/^n\(.*TCC\.db\)$/\1/p' | sort -u; }
for _ in $(seq 30); do [ "$(dbs | wc -l)" -ge 2 ] && break; sleep 1; done
[ "$(dbs | wc -l)" -ge 2 ] || { echo "user TCC database not found" >&2; exit 1; }

row() { # service client client_type [apple event target]
  local kind=NULL
  [ -z "${4:-}" ] || kind=0
  echo "INSERT OR REPLACE INTO access (service, client, client_type, auth_value, auth_reason, auth_version, indirect_object_identifier_type, indirect_object_identifier) VALUES ('kTCCService$1', '$2', $3, 2, 4, 1, $kind, '${4:-UNUSED}');"
}
sql() {
  echo ".timeout 20000"
  echo "BEGIN IMMEDIATE;"
  while read -r client type; do
    for service in Accessibility PostEvent ListenEvent ScreenCapture SystemPolicyAllFiles Microphone SystemPolicyDesktopFolder SystemPolicyDocumentsFolder SystemPolicyDownloadsFolder; do
      row "$service" "$client" "$type"
    done
    for target in com.apple.finder com.apple.systemevents com.apple.mail com.apple.Notes com.apple.Safari com.apple.Terminal com.apple.TextEdit com.apple.shortcuts.events; do
      row AppleEvents "$client" "$type" "$target"
    done
  done <<CLIENTS
$bundle 0
/Applications/Nitfix.app/Contents/MacOS/nitfix 1
$(readlink -f /opt/homebrew/bin/tart-guest-agent) 1
CLIENTS
  echo "COMMIT;"
}
files=$(dbs)
while read -r db; do sql | sudo sqlite3 -bail "$db"; done <<<"$files"
sudo killall tccd 2>/dev/null || true
defaults write com.apple.finder ShowPathbar -bool true
sudo pmset -a displaysleep 0 sleep 0
# The guest agent is hardened without the Apple events entitlement, so tccd would prompt anyway.
sudo codesign --force --sign - "$(readlink -f /opt/homebrew/bin/tart-guest-agent)"
