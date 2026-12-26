# media-keys-target with Podcasts and Spotify, while a video plays. Installs the real Spotify when it is missing.
# Neither plays here: Spotify needs an account, and Podcasts has no episode. music.sh proves playback with Music.
. /tmp/nitfix/scripts/media/lib.sh
K=media-keys-target; for app in com.apple.podcasts com.spotify.client com.apple.QuickTimePlayerX com.apple.Music; do grant AppleEvents $app; done
drive press UserNotificationCenter Allow
listed() { nitfixctl list --json | python3 -c '
import json, sys
def find(value):
    if isinstance(value, dict):
        if value.get("key") == "target": return value
        value = list(value.values())
    if isinstance(value, list):
        for one in value:
            if found := find(one): return found
def names(value):
    if isinstance(value, dict): value = list(value.values())
    return [name for one in value for name in names(one)] if isinstance(value, list) else [value] if value in ("Music", "Podcasts", "Spotify") else []
print(*names(find([one for one in json.load(sys.stdin) if one["id"] == "media-keys-target"])))'; }
if [ ! -d /Applications/Spotify.app ]; then
  check $K "Spotify is not listed before it is installed" eq "$(listed)" "Music Podcasts"
  HOMEBREW_NO_AUTO_UPDATE=1 brew install --cask spotify 2>&1 | tail -1
  sudo xattr -dr com.apple.quarantine /Applications/Spotify.app; sleep 2
fi
check $K "all three players are listed when installed" eq "$(listed)" "Music Podcasts Spotify"

front() { osascript -e 'tell application "System Events" to get name of first process whose frontmost is true'; }
video() { osascript -e 'tell application "QuickTime Player" to get playing of document 1' 2>&1; }
running() { pgrep -x "$1" >/dev/null; }
no_music() { ! running Music; }
killall Music Podcasts Spotify 2>/dev/null; cp /tmp/nitfix/scripts/audio/tone.mov /tmp/clip.mov; open -a "QuickTime Player" /tmp/clip.mov; sleep 4
osascript -e 'tell application "QuickTime Player" to set looping of document 1 to true' -e 'tell application "QuickTime Player" to play document 1'
open -a TextEdit; sleep 2; check $K "before: TextEdit is in front" eq "$(front)" TextEdit; check $K "before: the video plays" eq "$(video)" true
nitfixctl enable $K; sleep 0.5
for player in Podcasts Spotify; do
  open -a TextEdit; sleep 1
  id=$(echo $player | tr '[:upper:]' '[:lower:]'); nitfixctl run $K --args "{\"target\":\"$id\"}"; sleep 1; since=$(date '+%Y-%m-%d %H:%M:%S')
  drive media 16; check $K "play opens $player" until_true 15 running $player; sleep 6
  check $K "$player opens in the background" eq "$(front)" TextEdit
  sleep 6; for code in 16 17 18; do drive media $code; sleep 1.5; done
  check $K "with $player as the target the video goes on" eq "$(video)" true; check $K "and Music stays closed" no_music; shot "players-$id"
  echo "  what macOS logged about $player:"
  log show --start "$since" --info --debug --style compact --predicate "(process == \"$player\" OR process == \"mediaremoted\" OR process == \"nitfix\") AND (eventMessage CONTAINS[c] \"TogglePlayPause\" OR eventMessage CONTAINS[c] \"NextTrack\" OR eventMessage CONTAINS[c] \"PreviousTrack\" OR eventMessage CONTAINS[c] \"spfy\" OR eventMessage CONTAINS \"PlayPause\")" | grep -v "^Timestamp" | cut -c1-260 | head -14
  killall $player; sleep 2
done
nitfixctl run $K --args '{"target":"podcasts"}'; open -a TextEdit; sleep 1; drive media 17; until_true 15 running Podcasts; sleep 8
check $K "the next key also opens Podcasts in the background" eq "$(running Podcasts && front)" TextEdit; killall Podcasts; sleep 2
nitfixctl disable $K; drive media 16; sleep 2; check $K "off: the key no longer opens Spotify" eq "$(pgrep -x Spotify)" ""; echo "  video after that: $(video)"
killall "QuickTime Player" TextEdit Music 2>/dev/null; verdict $K
log show --last 4m --predicate 'process == "nitfix" AND subsystem CONTAINS "nitfix"' --style compact | tail -8
