"""Drives the release zip only through its interface, because a release has no nitfixctl."""
import json, os, subprocess, sys, time

import drive as d

APP = "Nitfix"
INSIDE = "/Applications/Nitfix.app/Contents"
SETTINGS = os.path.expanduser("~/Library/Application Support/Nitfix/settings.json")
SLUG = "finder-menu.copy-path"


def windows():
    return json.loads(d.ui("windows", APP))


def running():
    return bool(d.sh("pgrep", "-x", "nitfix", check=False))


def switched():
    try:
        return json.load(open(SETTINGS))["features"][SLUG]["enabled"]
    except (OSError, KeyError):
        return False


def contents():
    d.same("programs in Contents/MacOS", os.listdir(f"{INSIDE}/MacOS"), ["nitfix"])
    d.sh("codesign", "--verify", "--deep", "--strict", "/Applications/Nitfix.app")


def first_window_closes():
    d.until("the first window", windows)
    d.ui("key", 13, "cmd")
    d.until("the window to close", lambda: not windows())
    time.sleep(2)
    d.expect("Nitfix ended with its first window", running())


def runs_from_downloads():
    """Starts a quarantined copy where a browser leaves it, so macOS runs it from a random folder."""
    home = os.path.expanduser("~/Downloads/Nitfix.app")
    subprocess.run(["pkill", "-x", "nitfix"])
    d.until("the installed copy to end", lambda: not running())
    d.sh("rm", "-rf", home)
    d.sh("ditto", "/Applications/Nitfix.app", home)
    d.sh("sudo", "rm", "-rf", "/Applications/Nitfix.app")
    # 00c1: downloaded, and the person already chose Open Anyway.
    d.sh("xattr", "-r", "-w", "com.apple.quarantine", f"00c1;{int(time.time()):x};Safari;", home)
    d.sh("open", home)
    d.until("Nitfix to start", running, 20)
    time.sleep(3)
    path = d.sh("bash", "-c", "ps -o command= -p $(pgrep -x nitfix)")
    d.expect(f"macOS ran it in place: {path}", "AppTranslocation" in path)


def settings_survive_closing():
    for page in ("general", f"feature/{SLUG}", "general"):
        d.sh("open", f"nitfix://{page}")
        d.until("Settings", windows)
        time.sleep(0.5)
        d.ui("key", 13, "cmd")
        d.until("Settings to close", lambda: not windows())
    for wanted in (False, True):
        d.sh("open", f"nitfix://feature/{SLUG}")
        d.until("the switch", lambda: f"switch-{SLUG}" in d.ui("dump", APP))
        d.ui("press", APP, f"switch-{SLUG}")
        d.until(f"the switch to be {wanted}", lambda: switched() == wanted)
        d.ui("key", 13, "cmd")
        d.until("Settings to close", lambda: not windows())
    d.expect("Nitfix ended", running())


def finder_menu_works():
    file = d.write(d.fresh("release") / "a.txt")
    d.set_clipboard("before")
    d.expect("Copy Path shows while off", "Copy Path" not in d.titles(d.finder_menu([file])))
    d.sh("open", f"nitfix://feature/{SLUG}")
    d.until("the switch", lambda: f"switch-{SLUG}" in d.ui("dump", APP))
    d.ui("press", APP, f"switch-{SLUG}")
    d.until("the switch to be saved", switched)
    d.until("Copy Path in Finder", lambda: "Copy Path" in d.titles(d.finder_menu([file])), 25)
    d.finder_pick(["Copy Path"], [file])
    d.until("the path on the clipboard", lambda: d.clipboard() == str(file))


def strangers_are_refused():
    sock = os.path.expanduser("~/Library/Application Support/Nitfix/nitfix.sock")
    program = (
        "import socket,sys; s=socket.socket(socket.AF_UNIX); s.settimeout(3); s.connect(sys.argv[1]);"
        "s.sendall(b'{\"op\":\"list\"}\\n'); print(s.recv(65536).decode())"
    )
    answer = subprocess.run(["python3", "-c", program, sock], capture_output=True, text=True)
    d.expect(f"a stranger got: {answer.stdout[:200]}", SLUG not in answer.stdout)
    print(f"stranger got {answer.stdout.strip()[:160]!r} {answer.stderr.strip()[-120:]!r}")


def quits():
    d.ui("tray", APP, "Quit Nitfix")
    d.until("Nitfix to end", lambda: not running())


cases = [contents, first_window_closes, finder_menu_works, settings_survive_closing, strangers_are_refused, quits]
if "downloads" in sys.argv:
    cases = [runs_from_downloads, finder_menu_works]
failed = 0
for case in cases:
    try:
        case()
        print("PASS", case.__name__, flush=True)
    except Exception as error:
        failed += 1
        d.shot(f"release-{case.__name__}")
        print("FAIL", case.__name__, error, flush=True)
raise SystemExit(failed)
