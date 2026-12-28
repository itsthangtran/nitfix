"""The app itself: first screen, permission step, window, menu, launch at login and quit.

These are not catalog features, so this prints PASS or FAIL and writes no evidence.
"""
import os, subprocess, sys, time

import drive as d
import shell as s

SWITCHED = "pick-color"


def on():
    return {slug for slug, state in d.states().items() if state["enabled"]}


def confirm():
    """A finished first run, for checks that need the normal window. Leaves it open."""
    s.launch(clean=True)
    s.first_screen()
    s.press("turn-on")
    d.until("the features", lambda: s.ON_CLICK <= on())
    d.until("the next screen", lambda: "One more step" in s.texts() or s.in_settings())
    if s.has("finish"):
        s.press("finish")
    d.until("the normal window", s.in_settings)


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


def damaged_settings_are_kept_once():
    copies = lambda: sorted(s.DATA.glob("settings.damaged-*.json"))
    s.stop()
    s.launch(clean=True)
    s.first_screen()
    s.stop()
    s.DATA.mkdir(parents=True, exist_ok=True)
    d.write(s.SETTINGS, '{"features": {"pick')
    for _ in range(3):
        s.launch()
        s.first_screen()
    d.same("copies after three starts", len(copies()), 1)
    d.same("the copy", copies()[0].read_text(), '{"features": {"pick')
    d.same("the original", s.SETTINGS.read_text(), '{"features": {"pick')
    d.enable("pick-color")
    s.launch()
    time.sleep(3)
    d.same("features on", on(), {"pick-color"})
    d.same("copies at the end", len(copies()), 1)
    return "three starts with a damaged file showed the first screen and kept one copy, and a choice was saved after that"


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
    return f"{len(wanted)} chosen fixes, {len(s.ON_CLICK)} actions, and the login item"


def permission_step():
    s.stop()
    s.set_accessibility(False)
    try:
        s.launch(clean=True)
        s.first_screen()
        time.sleep(1)
        s.press("turn-on")
        d.until("the permission step", lambda: "One more step" in s.texts())
        time.sleep(1)
        d.shot("shell-permission-step")
        d.expect("the permission is not offered", s.has("open-accessibility"))
        d.expect("a granted permission is asked for", not s.has("open-automation"))
        s.press("open-accessibility")
        d.until("System Settings", lambda: d.ui("front") == "com.apple.systempreferences", 15)
        time.sleep(3)
        d.shot("shell-accessibility-settings")
    finally:
        s.set_accessibility(True)
        subprocess.run(["killall", "System Settings", "UserNotificationCenter"])
    d.until("the step to be done", lambda: "Everything is ready." in s.texts())
    d.shot("shell-permission-done")
    s.press("finish")
    d.until("the normal window", s.in_settings)
    return "offered Accessibility only, opened its place in System Settings, and finished once it was on"


def one_window():
    confirm()
    d.same("first tab", s.window()["title"], "General")
    d.expect("something is reported missing", not s.has("open-accessibility"))
    for tab in ("General", "Fixes", "Menu"):
        s.tab(tab)
        d.shot(f"shell-{tab.lower()}")
    texts = set()
    for slug in s.FIXES + sorted(s.ON_CLICK):
        d.expect(f"the switch of {slug} is wrong", s.value(f"switch-{slug}") == (slug in on()))
        texts |= set(s.texts())
    d.expect(f"a group is missing from {texts}", {"Files and keys", "Windows and Dock", "Music and screenshots", "Menu bar", "Screen"} <= texts)
    for wanted in (False, True):
        s.press(f"switch-{SWITCHED}")
        d.until(f"the engine to follow {wanted}", lambda: (SWITCHED in on()) == wanted)
        d.same("switch", s.value(f"switch-{SWITCHED}"), wanted)
    for how in ("red button", "Command+W", "red button"):
        s.close(how)
        s.open_window()
        d.same("tab", s.window()["title"], "Menu")
    s.close()
    d.expect("Nitfix ended", s.pid())
    return "three tabs with 19 right switches, one of them clicked both ways, and closed and opened again three times on the same tab"


def missing_permission_is_reported():
    confirm()
    s.tab("Menu")
    s.close()
    s.set_accessibility(False)
    try:
        # The app looks at the permissions when a window opens, so the second time it knows.
        s.open_window()
        d.until("the app to notice", lambda: "missing  accessibility" in d.ctl("permissions"))
        time.sleep(1)
        s.close()
        s.open_window()
        d.same("tab", s.window()["title"], "General")
        d.until("the button", lambda: s.has("open-accessibility"))
        d.shot("shell-missing")
    finally:
        s.set_accessibility(True)
    s.close()
    s.open_window()
    s.tab("General")
    d.until("the button to go away", lambda: not s.has("open-accessibility"))
    s.close()
    return "Settings opens on General with a button while Accessibility is off, gone once it is on"


def shortcut(slug):
    keys = d.states()[slug]["hotkey"]
    return keys and (keys["key"], sorted(name for name, on in keys["mods"].items() if on))


def options():
    """Shortcut, choice and app list, each through the controls of the window."""
    confirm()
    slug, field = "pick-color", "hotkey-pick-color"
    before = shortcut(slug)
    s.press(field)
    d.ui("key", 40, "cmd+alt")
    d.until("the shortcut", lambda: shortcut(slug) == (40, ["command", "option"]))
    d.shot("shell-shortcut")
    d.until("it on the button", lambda: "⌥⌘K" in d.ui("dump", s.APP))
    s.press(field)
    d.ui("key", d.ESCAPE)
    s.press(field)
    d.ui("key", 40)
    d.until("the reason against a plain letter", lambda: any("needs Command" in text for text in s.texts()))
    d.shot("shell-refused")
    d.ui("press", s.APP, "OK", "AXButton")
    d.same("shortcut after Escape and a plain letter", shortcut(slug), (40, ["command", "option"]))
    time.sleep(0.5)
    s.press("option-pick-color-format")
    time.sleep(0.5)
    d.ui("press", s.APP, "RGB")
    d.until("the choice", lambda: (d.states()[slug]["options"] or {}).get("format") == "rgb")
    s.press(field)
    d.ui("key", 51)
    d.until("the shortcut to go", lambda: shortcut(slug) is None)
    s.press("switch-quit-on-last-window")
    s.press("option-quit-on-last-window-excluded-apps")
    time.sleep(0.5)
    d.ui("press", s.APP, "Add app…", "AXButton")
    time.sleep(2)
    d.shot("shell-add-app")
    # A slash opens the field for a path.
    d.ui("key", 44)
    time.sleep(1)
    d.set_clipboard("/System/Applications/Calculator.app")
    for keys in ((0, "cmd"), (9, "cmd"), (36,), (36,)):
        d.ui("key", *keys)
        time.sleep(1)
    apps = lambda: (d.states()["quit-on-last-window"]["options"] or {}).get("excluded-apps")
    d.until("Calculator in the list", lambda: apps() == ["com.apple.calculator"])
    d.until("its name on the button", lambda: 'description="Calculator"' in d.ui("dump", s.APP))
    s.press("option-quit-on-last-window-excluded-apps")
    time.sleep(0.5)
    d.shot("shell-apps")
    d.ui("press", s.APP, "Remove Calculator")
    d.until("the empty list", lambda: apps() == [])
    d.ui("key", d.ESCAPE)
    time.sleep(0.5)
    s.close()
    return f"recorded over {before}, refused a plain letter, chose RGB, cleared the shortcut, added and removed an app"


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
    return "eleven actions in order, keep awake both ways with its mark, and 24 of 24 clicks opened the menu"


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


def an_open_sheet_does_not_block_quitting():
    """macOS refuses to quit or log out behind a sheet unless the sheet allows it."""
    def alert():
        s.press("hotkey-pick-color")
        d.ui("key", 40)
        d.until("the alert", lambda: any("needs Command" in text for text in s.texts()))

    def picker():
        s.press("switch-quit-on-last-window")
        s.press("option-quit-on-last-window-excluded-apps")
        time.sleep(0.5)
        d.ui("press", s.APP, "Add app…", "AXButton")
        time.sleep(2)

    for sheet in (alert, picker):
        confirm()
        sheet()
        d.script(f'tell application id "{s.APP}" to quit')
        d.until(f"the app to quit behind the {sheet.__name__}", lambda: not s.pid(), 12)
    return "a quit event ended the app behind the alert and behind the app picker"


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
s.remove_login_item()
try:
    s.main([first_screen_changes_nothing, nitfixctl_works_behind_it, damaged_settings_are_kept_once, turning_on_is_exact, permission_step, one_window, options, missing_permission_is_reported, menu, launch_at_login, an_open_sheet_does_not_block_quitting, quits], sys.argv[1:])
finally:
    s.set_accessibility(True)
    s.remove_login_item()
