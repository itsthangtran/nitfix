"""Drives the release zip only through its interface, because a release has no nitfixctl."""
import json, os, subprocess, time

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


failed = 0
for case in (contents, first_window_closes, finder_menu_works, strangers_are_refused, quits):
    try:
        case()
        print("PASS", case.__name__, flush=True)
    except Exception as error:
        failed += 1
        d.shot(f"release-{case.__name__}")
        print("FAIL", case.__name__, error, flush=True)
raise SystemExit(failed)
