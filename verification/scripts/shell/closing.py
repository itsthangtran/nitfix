"""Closing Settings, quitting and crashing: the app lives on after the first and puts settings back after the others.

"Open new screenshots for markup" is the one feature that changes a setting of macOS for as long as it is on: it needs
the floating thumbnail, so it turns that on for a person who had it off.
These are not catalog features, so this prints PASS or FAIL and writes no evidence.
"""
import json, pathlib, subprocess, sys, time

import drive as d

APP = "io.github.itsthangtran.nitfix"
SETTINGS = d.HOME / "Library/Application Support/Nitfix/settings.json"
SLUG = "screenshot-auto-preview"
SETTING = ("com.apple.screencapture", "show-thumbnail")
OFF, ON = "0", "1"
W, Q = 13, 12


def pid():
    return d.sh("pgrep", "-x", "nitfix", check=False)


def window():
    return next((one for one in json.loads(d.ui("windows", APP)) if one["title"]), None)


def tray(row):
    # By identifier: the Finder extension is also named Nitfix and comes first once the app restarts.
    # The app answers nitfixctl a moment before its icon is there.
    d.until("the icon", lambda: subprocess.run([d.UI, "tray", APP], capture_output=True).returncode == 0)
    d.ui("tray", APP, row)


def first_launch():
    subprocess.run(["pkill", "-x", "nitfix"])
    d.until("the old copy to end", lambda: not pid())
    SETTINGS.unlink(missing_ok=True)
    d.start_app()
    d.until("the first window", window, 12)
    time.sleep(1)


def from_menu():
    tray("Settings…")
    d.until("Settings", window, 12)
    d.until("Settings in front", lambda: d.ui("front") == APP)
    time.sleep(1)


def red_button():
    line = next(line for line in d.ui("dump", APP).splitlines() if "AXCloseButton" in line)
    x, y, w, h = d.rect(line)
    d.ui("click", x + w // 2, y + h // 2)


def command_w():
    d.ui("key", W, "cmd")


def closing_keeps_the_app():
    for show in (first_launch, from_menu):
        for close in (red_button, command_w):
            show()
            before = pid()
            close()
            time.sleep(2.5)
            d.same(f"the process after {show.__name__} and {close.__name__}", pid(), before)
            d.expect(f"{close.__name__} left the window open", not window())
    return "the red button and Command+W closed the first window and one from the menu"


def updates_while_closed():
    before = pid()
    for turn in range(3):
        from_menu()
        command_w()
        d.until("Settings to close", lambda: not window())
        d.ctl("disable" if turn % 2 else "enable", "keep-awake")
        time.sleep(1)
        d.same("the process after an update", pid(), before)
    from_menu()
    d.shot("closing-reopened")
    command_w()
    time.sleep(1)
    d.same("the process at the end", pid(), before)
    d.ctl("disable", "keep-awake")
    return "closed, updated and opened Settings three times"


def thumbnail():
    return d.sh("defaults", "read", *SETTING, check=False)


def changed():
    """The person has the thumbnail off, and the feature turns it on."""
    d.ctl("disable", SLUG)
    d.sh("defaults", "write", *SETTING, "-bool", "false")
    d.ctl("enable", SLUG)
    d.until("the feature's change", lambda: thumbnail() == ON)


def turned_off():
    d.ctl("disable", SLUG)
    d.until("the user's setting after turning it off", lambda: thumbnail() == OFF)
    d.sh("defaults", "delete", *SETTING)


def quitting_restores():
    def quit_event():
        d.script(f'tell application id "{APP}" to quit')

    def quit_event_with_window():
        from_menu()
        quit_event()

    def command_q():
        from_menu()
        d.ui("key", Q, "cmd")

    def menu_quit():
        tray("Quit Nitfix")

    changed()
    for way in (quit_event, quit_event_with_window, command_q, menu_quit):
        if not pid():
            d.start_app()
        d.until("the change after a start", lambda: thumbnail() == ON)
        time.sleep(1)
        way()
        d.until(f"{way.__name__} to end the app", lambda: not pid(), 12)
        d.same(f"the setting after {way.__name__}", thumbnail(), OFF)
    d.start_app()
    turned_off()
    return "a quit event with and without a window, Command+Q and Quit in the menu each put the setting back"


def crash_restores():
    """Killed with the setting changed, then started without the permission the feature needs."""
    def accessibility(state):
        library = pathlib.Path(d.__file__).with_name("without-accessibility.sh")
        print(" ", d.sh("bash", "-c", '. "$1"; accessibility "$2"', "bash", library, state), flush=True)

    changed()
    subprocess.run(["pkill", "-KILL", "-x", "nitfix"])
    d.until("the app to die", lambda: not pid())
    d.same("the setting left behind", thumbnail(), ON)
    try:
        accessibility("off")
        d.until("the user's setting after a start without Accessibility", lambda: thumbnail() == OFF)
    finally:
        accessibility("on")
    d.until("the change once Accessibility is back", lambda: thumbnail() == ON)
    turned_off()
    return "after a kill, a start without Accessibility put the setting back"


def choices_last():
    """Hidden desktop icons are what the person chose, so they stay hidden. The hold on sleep ends with the app."""
    def hidden():
        return d.sh("defaults", "read", "com.apple.WindowManager", "StandardHideDesktopIcons", check=False) == ON

    def held():
        # Only its own: macOS itself holds one for each app that starts, for about two seconds.
        return "(nitfix)" in d.sh("pmset", "-g", "assertions")

    def kill():
        subprocess.run(["pkill", "-KILL", "-x", "nitfix"])

    for slug in ("desktop-icons-toggle", "keep-awake"):
        d.enable(slug)
    d.expect("the icons were hidden before", not hidden())
    tray("Show desktop icons")
    d.until("the icons to hide", hidden)
    for way in (lambda: tray("Quit Nitfix"), kill):
        tray("Keep the Mac awake")
        d.until("the hold", held)
        way()
        d.until("the app to end", lambda: not pid(), 12)
        time.sleep(1)
        d.expect("the hold outlived the app", not held())
        d.expect("the icons came back", hidden())
        d.start_app()
        time.sleep(2)
        d.expect("the hold came back by itself", not held())
        d.expect("the icons came back with the app", hidden())
    tray("Show desktop icons")
    d.until("the icons to show", lambda: not hidden())
    for slug in ("desktop-icons-toggle", "keep-awake"):
        d.ctl("disable", slug)
    return "after Quit and after a kill the icons stayed hidden, the Mac could sleep, and both stayed so after a start"


failed = 0
d.prepare()
d.start_app()
for check in (closing_keeps_the_app, updates_while_closed, quitting_restores, crash_restores, choices_last):
    if sys.argv[1:] and check.__name__ not in sys.argv[1:]:
        continue
    try:
        print(f"PASS shell.{check.__name__}  {check()}", flush=True)
    except (d.Failed, subprocess.TimeoutExpired) as error:
        failed = 1
        d.shot(f"fail-shell-{check.__name__}")
        print(f"FAIL shell.{check.__name__}  {error}", flush=True)
sys.exit(failed)
