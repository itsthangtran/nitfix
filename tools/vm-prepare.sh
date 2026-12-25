#!/bin/bash
# Runs inside the golden VM. SIP is off there, so TCC rows can be written directly.
# Permission prompts are therefore proven on a real Mac, never here.
set -euo pipefail
bundle=$1
db="/Library/Application Support/com.apple.TCC/TCC.db"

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
sql | sudo sqlite3 -bail "$db"
sudo killall tccd 2>/dev/null || true
defaults write com.apple.finder ShowPathbar -bool true
sudo pmset -a displaysleep 0 sleep 0
sudo sqlite3 -cmd ".timeout 20000" "$db" "select client, count(*) from access where auth_value = 2 group by client"
