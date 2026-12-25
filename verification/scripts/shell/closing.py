"""Closing Settings and quitting: the app must live on after the first and put settings back after the second.

These are not catalog features, so this prints PASS or FAIL and writes no evidence.
"""
import json, subprocess, sys, time

import drive as d

APP = "io.github.itsthangtran.nitfix"
LAUNCHED = d.HOME / "Library/Application Support/Nitfix/launched"
W, Q = 13, 12


def pid():
    return d.sh("pgrep", "-x", "nitfix", check=False)


def window():
    return next((one for one in json.loads(d.ui("windows", APP)) if one["title"]), None)


def link():
    d.sh("open", "nitfix://general")
    d.until("Settings", window, 12)
    d.until("Settings in front", lambda: d.ui("front") == APP)
    time.sleep(1)


def first_launch():
    subprocess.run(["pkill", "-x", "nitfix"])
    d.until("the old copy to end", lambda: not pid())
    LAUNCHED.unlink(missing_ok=True)
    d.start_app()
    d.until("the first window", window, 12)
    time.sleep(1)


def tray(row):
    # By identifier: the Finder extension is also named Nitfix and comes first once the app restarts.
    d.ui("tray", APP, row)


def from_menu():
    tray("Settings…")
    d.until("Settings", window, 12)
    time.sleep(1)


def red_button():
    place = window()
    d.ui("click", int(place["x"]) + 23, int(place["y"]) + 24)


def command_w():
    d.ui("key", W, "cmd")


def closing_keeps_the_app():
    for show in (first_launch, from_menu, link):
        for close in (red_button, command_w):
            show()
            before = pid()
            close()
            time.sleep(2.5)
            d.same(f"the process after {show.__name__} and {close.__name__}", pid(), before)
            d.expect(f"{close.__name__} left the window open", not window())
    return "the red button and Command+W closed the first window, one from the menu and one from a link"


def updates_while_closed():
    before = pid()
    for turn, page in enumerate(("Finder", "Permissions", "Utilities")):
        link()
        d.ui("press", APP, f"page-{page}")
        time.sleep(0.6)
        command_w()
        d.until("Settings to close", lambda: not window())
        d.ctl("disable" if turn % 2 else "enable", "keep-awake")
        time.sleep(1)
        d.same("the process after an update", pid(), before)
        from_menu()
        d.shot(f"closing-{page}")
        command_w()
        time.sleep(1)
    d.same("the process at the end", pid(), before)
    return "changed page, closed, updated and opened Settings three times"


def quitting_restores():
    slug = "show-hidden-files"

    def hidden():
        return d.sh("defaults", "read", "com.apple.finder", "AppleShowAllFiles", check=False)

    def quit_event():
        d.script(f'tell application id "{APP}" to quit')

    def quit_event_with_window():
        link()
        quit_event()

    def command_q():
        link()
        d.ui("key", Q, "cmd")

    def menu_quit():
        tray("Quit Nitfix")

    d.ctl("disable", slug)
    d.sh("defaults", "delete", "com.apple.finder", "AppleShowAllFiles", check=False)
    before = hidden()
    d.ctl("enable", slug)
    changed = d.until("the feature's change", lambda: hidden() != before and hidden())
    for way in (quit_event, quit_event_with_window, command_q, menu_quit):
        if not pid():
            d.start_app()
        d.until("the change after a start", lambda: hidden() == changed)
        time.sleep(4)  # the feature restarts Finder, which takes the front for itself
        way()
        d.until(f"{way.__name__} to end the app", lambda: not pid(), 12)
        d.same(f"the setting after {way.__name__}", hidden(), before)
    d.start_app()
    d.ctl("disable", slug)
    return "a quit event with and without a window, Command+Q and Quit in the menu each put the setting back"


failed = 0
d.prepare()
d.start_app()
for check in (closing_keeps_the_app, updates_while_closed, quitting_restores):
    if sys.argv[1:] and check.__name__ not in sys.argv[1:]:
        continue
    try:
        print(f"PASS shell.{check.__name__}  {check()}", flush=True)
    except (d.Failed, subprocess.TimeoutExpired) as error:
        failed = 1
        d.shot(f"fail-shell-{check.__name__}")
        print(f"FAIL shell.{check.__name__}  {error}", flush=True)
sys.exit(failed)
