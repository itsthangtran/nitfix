"""The guest side of session-end.sh.

  prepare <way>   turns every fix on and starts a LaunchDaemon that writes down what happens, since the guest
                  agent ends with the session
  leave <way>     chooses Log Out or Restart in the Apple menu and confirms it
"""
import pathlib, plistlib, sys, time

import drive as d

SETTING = ("com.apple.screencapture", "show-thumbnail")
FIXES = ("finder-cut-paste", "option-n-new-file", "guard-command-q", "dock-click-active-app", "unminimize-on-activate",
         "block-music-launch", "quit-on-last-window", "green-button-fill", "screenshot-copy", "screenshot-auto-preview")
LOG = "/var/tmp/nitfix-session.log"
NAME = "io.github.itsthangtran.nitfix.session-watch"
# Nobody can log in after a log out, so the watcher restarts the Mac.
WATCH = """
echo boot >>LOG
while :; do
  console=$(stat -f %Su /dev/console)
  now="$console $(pgrep -x nitfix | wc -l | tr -d ' ') $(sudo -u admin -H defaults read com.apple.screencapture show-thumbnail 2>/dev/null || echo unset)"
  [ "$now" = "$last" ] || echo "$(perl -MTime::HiRes=time -e 'printf "%.2f", time') $now" >>LOG
  last=$now
  if [ "$console" != root ]; then away=0; elif [ $((away += 1)) = 60 ] && [ -e /var/tmp/nitfix-log-out ]; then rm /var/tmp/nitfix-log-out; shutdown -r now; fi
  sleep 0.1
done
""".replace("LOG", LOG)


def prepare(way):
    d.prepare()
    d.start_app()
    d.sh("defaults", "write", *SETTING, "-bool", "false")
    for slug in FIXES:
        d.enable(slug)
    d.enable("keep-awake")
    d.tray("Keep the Mac awake")
    d.until("the fix to turn the thumbnail on", lambda: d.sh("defaults", "read", *SETTING) == "1")
    d.sh("sudo", "rm", "-f", LOG)
    plist = pathlib.Path("/tmp/watch.plist")
    plist.write_bytes(plistlib.dumps({"Label": NAME, "ProgramArguments": ["/bin/bash", "-c", WATCH], "RunAtLoad": True}))
    place = f"/Library/LaunchDaemons/{NAME}.plist"
    d.sh("sudo", "cp", plist, place)
    d.sh("sudo", "chown", "root:wheel", place)
    d.sh("sudo", "launchctl", "bootstrap", "system", place)
    d.until("the watcher", lambda: pathlib.Path(LOG).read_text().count("\n") >= 2)


def leave(way):
    if way == "logout":
        pathlib.Path("/var/tmp/nitfix-log-out").touch()
    d.sh("open", "-a", "Finder")
    d.ui("menubar", d.FINDER, "Apple", "Log Out*" if way == "logout" else "Restart…")
    time.sleep(1.5)
    d.shot("session-end")
    d.sh("ditto", d.RUNS / "session-end.png", f"/Volumes/My Shared Files/runs/session-end-{way}.png", check=False)
    d.sh("sudo", "bash", "-c", f"echo {time.time():.2f} confirmed >>{LOG}")
    d.ui("key", d.RETURN)


{"prepare": prepare, "leave": leave}[sys.argv[1]](sys.argv[2])
