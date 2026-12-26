# auto-quit-apps, the microphone part: QuickTime Player records from the virtual BlackHole input. run.py has the rest.
. /tmp/nitfix/scripts/media/lib.sh
A=auto-quit-apps; Q=com.apple.QuickTimePlayerX; grant AppleEvents $Q; drive press UserNotificationCenter Allow
while read -r db; do
  sudo sqlite3 "$db" ".timeout 20000" "INSERT OR REPLACE INTO access (service, client, client_type, auth_value, auth_reason, auth_version, indirect_object_identifier) VALUES ('kTCCServiceMicrophone','$Q',0,2,4,1,'UNUSED');"
done <<<"$(sudo lsof -c tccd -Fn 2>/dev/null | sed -n 's/^n\(.*TCC\.db\)$/\1/p' | sort -u)"
sudo killall tccd; sleep 1; killall "QuickTime Player" 2>/dev/null; sleep 1
loopback_on 2ch; runs() { pgrep -x "$1" >/dev/null; }; gone() { ! runs "$1"; }
nitfixctl set $A "{\"app-1\":\"$Q\",\"minutes-1\":1,\"app-2\":\"com.apple.TextEdit\",\"minutes-2\":1}"; nitfixctl enable $A
open -a TextEdit; open -a "QuickTime Player"; sleep 3
osascript -e 'tell application "QuickTime Player" to start (new audio recording)'; sleep 3; shot recording
osascript -e 'tell application "Finder" to activate'; left=$SECONDS; echo "  recording, both apps left"
check $A "TextEdit, which records nothing, quits after a minute" until_true 85 gone TextEdit; echo "    after $((SECONDS - left)) s"
sleep $((left + 92 - SECONDS)); check $A "QuickTime Player still runs after 92 s, because it records" runs "QuickTime Player"
# An unsaved recording would make QuickTime Player ask before it quits, so it is thrown away.
osascript -e 'tell application "QuickTime Player" to stop document 1'; ended=$SECONDS; sleep 2
perl -e 'alarm 20; exec @ARGV' osascript -e 'tell application "QuickTime Player" to close every document saving no'; osascript -e 'tell application "Finder" to activate'; shot recording-stopped
check $A "and quits once it stopped" until_true 40 gone "QuickTime Player"; echo "    after $((SECONDS - ended)) s"
nitfixctl disable $A; killall "QuickTime Player" 2>/dev/null; loopback_off; verdict $A
