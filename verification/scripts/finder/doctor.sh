#!/bin/bash
nitfixctl permissions
sudo sqlite3 "/Library/Application Support/com.apple.TCC/TCC.db" "select service,client,client_type,auth_value,length(csreq) from access where client like '%nitfix%'"
sqlite3 "$HOME/Library/Application Support/com.apple.TCC/TCC.db" "select service,client,client_type,auth_value,length(csreq),indirect_object_identifier from access where client like '%nitfix%'"
codesign -d -r- /Applications/Nitfix.app 2>&1
