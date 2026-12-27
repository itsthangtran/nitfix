"""Drives the release zip only through its interface, because a release has no nitfixctl.

smoke.py             the installed app
smoke.py downloads   a downloaded copy that macOS runs from a random folder
"""
import os, subprocess, sys, time

import drive as d
import shell as s

INSTALLED = "/Applications/Nitfix.app"
SWITCHED = "pick-color"


def contents():
    d.same("programs in Contents/MacOS", os.listdir(f"{INSTALLED}/Contents/MacOS"), ["nitfix"])
    d.expect("an extension is inside", not os.path.exists(f"{INSTALLED}/Contents/PlugIns"))
    d.sh("codesign", "--verify", "--deep", "--strict", INSTALLED)


def first_screen_changes_nothing():
    s.launch(clean=True)
    s.first_screen()
    d.shot("release-first-screen")
    d.same("preselected", s.chosen(), s.RECOMMENDED)
    s.close()
    d.expect("settings were written", not s.SETTINGS.exists())
    s.launch()
    s.first_screen()


def runs_from_downloads():
    """Starts a quarantined copy where a browser leaves it, so macOS runs it from a random folder."""
    home = d.HOME / "Downloads/Nitfix.app"
    s.stop()
    d.sh("rm", "-rf", home, s.DATA)
    d.sh("ditto", INSTALLED, home)
    d.sh("sudo", "rm", "-rf", INSTALLED)
    # 00c1: downloaded, and the person already chose Open Anyway.
    d.sh("xattr", "-r", "-w", "com.apple.quarantine", f"00c1;{int(time.time()):x};Safari;", home)
    d.sh("open", home)
    d.until("Nitfix to start", s.pid, 20)
    path = d.sh("bash", "-c", "ps -o command= -p $(pgrep -x nitfix)")
    d.expect(f"macOS ran it in place: {path}", "AppTranslocation" in path)
    s.first_screen()


def turning_on_is_exact():
    s.press("choose-unminimize-on-activate")
    s.press("choose-screenshot-copy")
    s.press("turn-on")
    wanted = s.RECOMMENDED - {"unminimize-on-activate"} | {"screenshot-copy"} | s.ON_CLICK
    d.until("the saved choice", lambda: s.saved() == wanted)
    time.sleep(2)
    return f"login item registered: {s.login_item()}"


def permission_step_ends():
    d.until("the permission step or the window", lambda: "One more step" in s.texts() or s.in_settings())
    d.shot("release-after-turn-on")
    seen = s.texts()[:6]
    if s.has("finish"):
        s.press("finish")
    d.until("the window", s.in_settings)
    d.shot("release-window")
    s.close()
    return f"first saw {seen}"


def login_item_is_registered():
    d.expect("no login item", s.login_item())


def an_action_works():
    held = lambda: "(nitfix)" in d.sh("pmset", "-g", "assertions")
    d.tray(s.MENU[0])
    d.until("Nitfix to keep the Mac awake", held)
    d.tray(s.MENU[0])
    d.until("the Mac to sleep again", lambda: not held())


def finder_has_no_rows():
    file = d.write(d.fresh("release") / "a.txt")
    for where in ({"paths": [file]}, {"paths": [file.parent]}, {"container": file.parent}):
        shown = d.titles(d.finder_menu(**where))
        gone = [title for title in shown if title in ("Copy path", "New text file") or title.startswith("Open in ") and title != "Open in New Tab"]
        d.expect(f"Finder still shows {gone}", not gone)


def switches_survive_closing():
    for wanted in (False, True):
        s.open_window()
        s.press(f"switch-{SWITCHED}")
        d.until(f"the switch to be {wanted}", lambda: (SWITCHED in s.saved()) == wanted)
        s.close()
    d.expect("Nitfix ended", s.pid())


def nothing_is_experimental():
    s.open_window()
    texts = set()
    for slug in s.FIXES + sorted(s.ON_CLICK):
        s.reveal(f"switch-{slug}")
        texts |= set(s.texts())
    s.close()
    d.expect("a feature without evidence is in the release", "Experimental" not in texts)


def menu():
    d.same("menu", d.titles(s.menu_rows()), s.MENU + s.APP_ROWS)
    s.remove_login_item()


def strangers_are_refused():
    program = (
        "import contextlib,socket,sys; s=socket.socket(socket.AF_UNIX); s.settimeout(3); s.connect(sys.argv[1])\n"
        "with contextlib.suppress(OSError): s.sendall(b'{\"op\":\"list\"}\\n')\n"
        "print(s.recv(65536).decode())"
    )
    answer = subprocess.run(["python3", "-c", program, s.DATA / "nitfix.sock"], capture_output=True, text=True)
    d.expect(f"a stranger got {answer.stdout[:200]!r} {answer.stderr[-200:]!r}", "does not accept requests from other programs" in answer.stdout)
    return f"a stranger got {answer.stdout.strip()[:160]!r}"


def quits():
    d.tray("Quit Nitfix")
    d.until("Nitfix to end", lambda: not s.pid())


d.prepare()
if "downloads" in sys.argv:
    s.main([runs_from_downloads, turning_on_is_exact, permission_step_ends, an_action_works, finder_has_no_rows, menu, quits])
s.main([contents, first_screen_changes_nothing, turning_on_is_exact, permission_step_ends, login_item_is_registered, an_action_works, finder_has_no_rows, switches_survive_closing, nothing_is_experimental, menu, strangers_are_refused, quits])
