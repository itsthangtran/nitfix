# media-keys-target with Podcasts, while a video plays in QuickTime Player.
. /tmp/nitfix/scripts/media/lib.sh
K=media-keys-target; for app in com.apple.podcasts com.apple.QuickTimePlayerX com.apple.Music; do grant AppleEvents $app; done
drive press UserNotificationCenter Allow; killall Music Podcasts 2>/dev/null; sleep 1
# The first item of the Controls menu is Play or Pause.
state() { osascript -e 'tell application "System Events" to tell process "Podcasts" to get name of menu item 1 of menu 1 of menu bar item 6 of menu bar 1' 2>&1; }
playing() { [ "$(state)" = Pause ]; }
paused() { [ "$(state)" = Play ]; }
running() { pgrep -x Podcasts >/dev/null; }
stopped() { ! running; }
buttons() { drive tree Podcasts 24 | grep AXButton | grep -v "tabBar" | grep -v "miniPlayer"; }
place() { drive tree Podcasts 24 | grep AXSlider | cut -c1-200 | head -3; }
front() { osascript -e 'tell application "System Events" to get name of first process whose frontmost is true'; }
video() { osascript -e 'tell application "QuickTime Player" to get playing of document 1' 2>&1; }

open "podcasts://podcasts.apple.com/us/podcast/id1200361736"; sleep 14; shot podcast-show; buttons | cut -c1-150 | head -14
for name in "Latest Episode" "Play" "Resume"; do
  read -r x y w h <<<"$(buttons | grep -m1 "|$name" | sed -E 's/.*\|(-?[0-9]+),(-?[0-9]+)\|([0-9]+),([0-9]+)\|[^|]*$/\1 \2 \3 \4/')"
  [ -n "${h:-}" ] || continue
  echo "  click $name"; drive click $((x + w / 2)) $((y + h / 2)); until_true 20 playing && break
done
if playing; then echo "  an episode plays"; sleep 6; drive press Podcasts Pause; until_true 5 paused; else echo "  no episode plays"; fi
shot podcast-episode; echo "  Controls menu: $(state)"

cp /tmp/nitfix/scripts/audio/tone.mov /tmp/clip.mov; open -a "QuickTime Player" /tmp/clip.mov; sleep 4
osascript -e 'tell application "QuickTime Player" to set looping of document 1 to true' -e 'tell application "QuickTime Player" to play document 1'
open -a TextEdit; sleep 2; echo "  video plays: $(video), front $(front)"
nitfixctl run $K --args '{"target":"podcasts"}'; nitfixctl enable $K; sleep 1
drive media 16; check $K "play starts Podcasts" until_true 8 playing; check $K "TextEdit stays in front" eq "$(front)" TextEdit
check $K "the video goes on" eq "$(video)" true; check $K "Music stays closed" [ -z "$(pgrep -x Music)" ]; shot podcast-playing
echo "  before next: $(place)"; drive media 17; sleep 3; echo "  after next: $(place)"; drive media 18; sleep 3; echo "  after previous: $(place)"
drive media 16; check $K "play again pauses" until_true 6 paused; check $K "the video still goes on" eq "$(video)" true
killall Podcasts; until_true 8 stopped; sleep 1
drive media 16; check $K "opens Podcasts when it is closed" until_true 15 running; check $K "in the background" eq "$(front)" TextEdit
check $K "and plays" until_true 20 playing; check $K "still without Music" [ -z "$(pgrep -x Music)" ]; shot podcast-reopened
nitfixctl disable $K; killall Podcasts "QuickTime Player" TextEdit; verdict $K
log show --last 4m --predicate 'process == "nitfix" AND subsystem CONTAINS "nitfix"' --style compact | tail -8
