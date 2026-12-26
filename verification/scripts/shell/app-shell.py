"""The app itself: first screen, permission step, window, menu, launch at login and quit.

These are not catalog features, so this prints PASS or FAIL and writes no evidence.
"""
import os, subprocess, sys, time

import drive as d
import shell as s

COPY_PATH = "finder-menu.copy-path"


def on():
    return {slug for slug, state in d.states().items() if state["enabled"]}


def confirm():
    """A finished first run, for checks that need the normal window. Leaves it open."""
    s.launch(clean=True)
    s.first_screen()
    s.press("turn-on")
    d.until("the features", lambda: s.ON_CLICK <= on())
    d.until("the next screen", lambda: {"One more step", "Fixes"} & set(s.texts()))
    if s.has("finish"):
        s.press("finish")
    d.until("the normal window", lambda: "Fixes" in s.texts())


def first_screen_changes_nothing():
    s.launch(clean=True)
    s.first_screen()
    d.shot("shell-first-screen")
    d.same("preselected", s.chosen(), s.RECOMMENDED)
    d.expect("launch at login is not preselected", s.value("choose-launch-at-login"))
    s.press("choose-finder-cut-paste")
    s.close()
    d.same("menu", d.titles(s.menu_rows()), s.APP_ROWS)
    d.same("features on", on(), set())
    d.expect("settings were written", not s.SETTINGS.exists())
    d.expect("the login item was registered", not s.login_item())
    s.launch()
    s.first_screen()
    return "closed without a choice: nothing on, no settings.json, no login item, and back after a relaunch"


def nitfixctl_works_behind_it():
    s.launch(clean=True)
    s.first_screen()
    d.enable("pick-color", {"format": "rgb"})
    d.same("features on", on(), {"pick-color"})
    d.expect("the first screen went away", "Welcome to Nitfix" in s.texts())
    d.expect("the menu lacks the action", "Pick a color" in d.titles(s.menu_rows()))
    s.launch()
    time.sleep(3)
    d.expect("the first screen came back over saved settings", not s.window())
    return "enable, set and list worked, the first screen stayed, and a relaunch opened no window"


def turning_on_is_exact():
    s.launch(clean=True)
    s.first_screen()
    s.press("choose-block-music-launch")
    s.press("choose-screenshot-copy")
    wanted = s.RECOMMENDED - {"block-music-launch"} | {"screenshot-copy"}
    d.same("chosen", s.chosen(), wanted)
    s.press("turn-on")
    d.until("the features", lambda: on() == wanted | s.ON_CLICK)
    d.until("the login item", s.login_item)
    d.same("saved", s.saved(), wanted | s.ON_CLICK)
    d.same("problems", {slug: state["problem"] for slug, state in d.states().items() if state["enabled"] and state.get("problem")}, {})
    return f"{len(wanted)} chosen fixes, {len(s.ON_CLICK)} actions and Finder items, and the login item"


def permission_step():
    s.set_extension("ignore")
    try:
        s.launch(clean=True)
        s.first_screen()
        time.sleep(1)
        s.press("turn-on")
        d.until("the permission step", lambda: "One more step" in s.texts())
        time.sleep(1)
        d.shot("shell-permission-step")
        d.expect("the extension is not offered", s.has("open-finder-extension"))
        d.expect("a granted permission is asked for", not s.has("open-accessibility"))
        s.press("open-finder-extension")
        d.until("System Settings", lambda: d.ui("front") == "com.apple.systempreferences", 15)
        time.sleep(12)
        d.shot("shell-extension-settings")
    finally:
        s.set_extension("use")
        subprocess.run(["killall", "System Settings"])
    time.sleep(1)
    d.sh("open", "/Applications/Nitfix.app")
    d.until("the step to be done", lambda: "Everything is ready." in s.texts())
    d.shot("shell-permission-done")
    s.press("finish")
    d.until("the normal window", lambda: "Fixes" in s.texts())
    return "offered the Finder extension only, opened its place in System Settings, and finished once it was on"


def one_window():
    confirm()
    d.expect("something is reported missing", not s.has("open-accessibility") and not s.has("open-finder-extension"))
    d.shot("shell-window")
    texts = set()
    for slug in s.FIXES + sorted(s.ON_CLICK):
        d.expect(f"the switch of {slug} is wrong", s.value(f"switch-{slug}") == (slug in on()))
        texts |= set(s.texts())
    d.expect(f"a group is missing from {texts}", {"Fixes", "Screen", "Menu bar", "Finder menu"} <= texts)
    for wanted in (False, True):
        s.press(f"switch-{COPY_PATH}")
        d.until(f"the engine to follow {wanted}", lambda: (COPY_PATH in on()) == wanted)
        d.same("switch", s.value(f"switch-{COPY_PATH}"), wanted)
    s.press("options-pick-color")
    s.reveal("hotkey-pick-color")
    d.shot("shell-options")
    for how in ("red button", "Command+W", "red button"):
        s.close(how)
        s.open_window()
    s.close()
    d.expect("Nitfix ended", s.pid())
    return "four groups with 23 right switches, one of them clicked both ways, options, and closed and opened again three times"


def missing_extension_is_reported():
    confirm()
    s.set_extension("ignore")
    try:
        s.launch()
        time.sleep(2)
        s.open_window()
        d.until("the line on top", lambda: s.has("open-finder-extension"))
        d.shot("shell-missing")
    finally:
        s.set_extension("use")
    s.close()
    s.open_window()
    d.until("the line to go away", lambda: not s.has("open-finder-extension"))
    s.close()
    return "a line on top while the Finder extension is off, gone once it is on"


def awake():
    """The mark in the menu, and whether macOS holds an assertion of Nitfix."""
    row = next(row for row in s.menu_rows() if row["title"] == s.MENU[0])
    return bool(row.get("checked")), f"pid {s.pid()}(" in d.sh("pmset", "-g", "assertions")


def menu():
    confirm()
    s.close()
    d.same("menu", d.titles(s.menu_rows()), s.MENU + s.APP_ROWS)
    d.same("awake before", awake(), (False, False))
    for wanted in (True, False):
        d.tray(s.MENU[0])
        d.until(f"awake to be {wanted}", lambda: awake() == (wanted, wanted))
    missed = []
    for turn in range(24):
        if turn % 2:
            s.open_window()
        time.sleep((0.3, 1)[turn // 2 % 2])
        done = subprocess.run([d.UI, "tray", s.APP], capture_output=True, text=True, env={**os.environ, "HOLD_MS": ("30", "80", "150")[turn % 3]})
        if done.returncode or "Quit Nitfix" not in done.stdout:
            missed.append(turn)
    d.expect(f"missed clicks: {missed}", not missed)
    return "nine actions in order, keep awake both ways with its mark, and 24 of 24 clicks opened the menu"


def launch_at_login():
    confirm()
    d.until("the login item", s.login_item)
    s.close()
    d.tray("Launch at login")
    d.until("the login item to go", lambda: not s.login_item())
    s.open_window()
    d.same("switch", s.value("switch-launch-at-login"), False)
    s.press("switch-launch-at-login")
    d.until("the login item to return", s.login_item)
    s.press("switch-launch-at-login")
    d.until("the login item to go again", lambda: not s.login_item())
    return "Turn on registered it, the menu removed it, and the window switch did both"


def quits():
    confirm()
    old = s.pid()
    d.tray("Quit Nitfix")
    d.until("the app to quit", lambda: not s.pid())
    s.launch()
    d.until("the features again", lambda: s.ON_CLICK <= on())
    time.sleep(2)
    d.expect("a window opened by itself", not s.window())
    return f"pid {old} ended, and a new start kept the choice and opened no window"


d.prepare()
try:
    s.main([first_screen_changes_nothing, nitfixctl_works_behind_it, turning_on_is_exact, permission_step, one_window, missing_extension_is_reported, menu, launch_at_login, quits], sys.argv[1:])
finally:
    s.set_extension("use")
