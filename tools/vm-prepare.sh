#!/bin/bash
# Runs inside the golden VM. SIP is off there, so TCC rows can be written directly.
# Permission prompts are therefore proven on a real Mac, never here.
set -euo pipefail
bundle=$1
system="/Library/Application Support/com.apple.TCC/TCC.db"
user="$HOME/Library/Application Support/com.apple.TCC/TCC.db"

grant() { # db service client client_type target
  local target=${5:-UNUSED} kind=NULL
  [ "$target" = UNUSED ] || kind=0
  sudo sqlite3 "$1" "INSERT OR REPLACE INTO access (service, client, client_type, auth_value, auth_reason, auth_version, indirect_object_identifier_type, indirect_object_identifier) VALUES ('$2', '$3', $4, 2, 4, 1, $kind, '$target');"
}
clients() { echo "$bundle 0"; echo "/Applications/Nitfix.app/Contents/MacOS/nitfix 1"; }
agent=$(ps -axo comm= | grep -m1 tart-guest-agent || true)
{ clients; [ -z "$agent" ] || echo "$agent 1"; echo "/usr/libexec/sshd-keygen-wrapper 1"; } | while read -r client type; do
  for service in Accessibility PostEvent ListenEvent ScreenCapture SystemPolicyAllFiles; do
    grant "$system" "kTCCService$service" "$client" "$type"
  done
  for service in Microphone SystemPolicyDesktopFolder SystemPolicyDocumentsFolder SystemPolicyDownloadsFolder; do
    grant "$user" "kTCCService$service" "$client" "$type"
  done
  for target in com.apple.finder com.apple.systemevents com.apple.mail com.apple.Notes com.apple.Safari com.apple.Terminal com.apple.TextEdit com.apple.shortcuts.events; do
    grant "$user" kTCCServiceAppleEvents "$client" "$type" "$target"
  done
done
sudo killall tccd 2>/dev/null || true
defaults write com.apple.finder ShowPathbar -bool true
sudo pmset -a displaysleep 0 sleep 0
sqlite3 "$user" "select service, client, auth_value from access where client like '%nitfix%'" | head -3
