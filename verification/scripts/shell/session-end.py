"""Logging out and restarting must put the macOS settings back before the session is gone.

Host side: session-end.sh. The guest agent ends with the session, so a LaunchDaemon writes what it sees to LOG.
  session-end.py prepare       turns both features on and starts the watcher
  session-end.py leave <row>   chooses that row of the Apple menu and confirms it
  session-end.py watch         the watcher itself, as root
"""
import json, os, pathlib, plistlib, pwd, subprocess, sys, threading, time

APP = "io.github.itsthangtran.nitfix"
WATCHER = "io.github.itsthangtran.nitfix.session-watch"
LOG = "/var/tmp/nitfix-session.log"
KEPT = "/var/tmp/nitfix-session"
SETTINGS = [("com.apple.finder", "AppleShowAllFiles"), ("com.apple.dock", "autohide"), ("com.apple.dock", "autohide-delay")]


def settings():
    """Read as the user, in a new process each time, so nothing of Nitfix or the old session answers."""
    values = {}
    for domain, key in SETTINGS:
        done = subprocess.run(["sudo", "-u", "admin", "-H", "defaults", "read", domain, key], capture_output=True, text=True)
        values[f"{domain} {key}"] = done.stdout.strip() if done.returncode == 0 else "not set"
    return values


def say(what, value):
    with open(LOG, "a") as log:
        log.write(f"{time.time():.2f}\t{what}\t{value}\n")
        log.flush()
        os.fsync(log.fileno())


def watch_settings(latest):
    last = None
    while True:
        latest["settings"] = json.dumps(settings())
        if latest["settings"] != last:
            last = latest["settings"]
            say("settings", last)
        time.sleep(0.1)


def watch():
    """Reading settings can stall while the session ends, so processes are timed on their own."""
    say("watcher", "started")
    last, ended, latest = {}, None, {}
    threading.Thread(target=watch_settings, args=(latest,), daemon=True).start()
    while True:
        names = subprocess.run(["ps", "-axo", "comm"], capture_output=True, text=True).stdout.splitlines()
        running = {name.rsplit("/", 1)[-1] for name in names}
        now = {name: name in running for name in ("nitfix", "Finder", "Dock")}
        now["console"] = pwd.getpwuid(os.stat("/dev/console").st_uid).pw_name
        for what, value in now.items():
            if last.get(what) != value:
                say(what, value)
        last = now
        # After a log out only the login window is left, and nobody is there to log in.
        if now["console"] != "root":
            ended = None
        elif ended is None:
            ended = time.time()
        elif time.time() - ended > 12 and os.path.exists("/var/tmp/nitfix-log-out"):
            os.remove("/var/tmp/nitfix-log-out")
            say("settings at the login window", latest["settings"])
            subprocess.run(["shutdown", "-r", "now"])
            return
        time.sleep(0.02)


def login_item(d):
    blocks = d.sh("sudo", "sfltool", "dumpbtm", check=False).split("\n #")
    found = [line.strip() for block in blocks if f"Bundle Identifier: {APP}\n" in block for line in block.splitlines() if "Disposition" in line]
    return found or "never set"


def prepare(on):
    import drive as d
    d.prepare()
    d.start_app()
    slugs = ("show-hidden-files", "dock-block-edge-reveal")
    for slug in slugs:
        d.ctl("disable", slug)
    time.sleep(3)
    # Known values, one of them absent: an earlier lease may have ended the app without a quit.
    d.sh("defaults", "delete", "com.apple.finder", "AppleShowAllFiles", check=False)
    d.sh("defaults", "write", "com.apple.dock", "autohide", "-bool", "false")
    d.sh("defaults", "write", "com.apple.dock", "autohide-delay", "-float", "0.3")
    before = settings()
    if on:
        for slug in slugs:
            d.enable(slug)
        time.sleep(6)
        d.expect(f"a setting did not change: {before} {settings()}", all(settings()[key] != before[key] for key in before))
    else:
        subprocess.run(["osascript", "-e", f'tell application id "{APP}" to quit'])
        d.until("Nitfix to end", lambda: subprocess.run(["pgrep", "-x", "nitfix"], capture_output=True).returncode)
    print("before", json.dumps(before), flush=True)
    print("now   ", json.dumps(settings()), flush=True)
    print("launch at login", login_item(d), flush=True)
    kept = pathlib.Path(KEPT)
    d.sh("sudo", "rm", "-rf", kept, LOG)
    kept.mkdir()
    d.sh("cp", __file__, kept / "session-end.py")
    plist = {"Label": WATCHER, "ProgramArguments": ["/usr/bin/python3", str(kept / "session-end.py"), "watch"], "RunAtLoad": True,
             "AbandonProcessGroup": True}
    (kept / "watch.plist").write_bytes(plistlib.dumps(plist))
    place = f"/Library/LaunchDaemons/{WATCHER}.plist"
    subprocess.run(["sudo", "launchctl", "bootout", f"system/{WATCHER}"], capture_output=True)
    d.sh("sudo", "cp", kept / "watch.plist", place)
    d.sh("sudo", "chown", "root:wheel", place)
    d.sh("sudo", "launchctl", "bootstrap", "system", place)
    d.until("the watcher", lambda: "settings" in pathlib.Path(LOG).read_text())


def leave(row):
    import drive as d
    if row.startswith("Log Out"):
        pathlib.Path("/var/tmp/nitfix-log-out").touch()
    d.sh("open", "-a", "Finder")
    d.ui("menubar", "com.apple.finder", "Apple", row)
    time.sleep(1.5)
    d.shot("session-dialog")
    d.sh("ditto", d.RUNS / "session-dialog.png", "/Volumes/My Shared Files/runs/session-dialog.png", check=False)
    d.sh("sudo", "python3", "-c", f"import time; open({LOG!r}, 'a').write(f'{{time.time():.2f}}\\tconfirmed\\t{row}\\n')")
    d.ui("key", 36)


if sys.argv[1] == "watch":
    watch()
elif sys.argv[1] == "prepare":
    prepare(sys.argv[2] == "on")
else:
    leave(sys.argv[2])
