"""Keep the Mac awake, Clear all notifications and Show desktop icons, clicked in the menu bar menu."""
import json, os, pathlib, subprocess, time

import drive as d

CENTER = "com.apple.notificationcenterui"
AGENT = "/System/Library/LaunchAgents/com.apple.notificationcenterui.plist"
HOTKEY, FOUR = "cmd+ctrl+alt+4", 21


def rows():
    shown = json.loads(d.tray())
    time.sleep(0.5)  # the menu still fades out, and a click would land on it
    return shown


def checked(title):
    """Whether the row has a checkmark. Opening the menu asks the feature again."""
    row = next((row for row in rows() if row["title"] == title), None)
    d.expect(f"{title} is not in the menu", row)
    return row.get("checked", False)


def gone_from_menu(title):
    d.expect(f"{title} is still in the menu", title not in d.titles(rows()))


def keep_awake(slug):
    row = "Keep the Mac awake"

    def held():
        lines = d.sh("pmset", "-g", "assertions").splitlines()
        return any("nitfix" in line and "PreventUserIdleDisplaySleep" in line for line in lines)

    d.enable(slug)
    d.expect("Nitfix kept the Mac awake before the click", not held() and not checked(row))
    d.step("click Keep the Mac awake in the menu")
    d.tray(row)
    d.until("macOS to list the hold", held)
    d.expect("the row has no checkmark", checked(row))
    d.step("click it again")
    d.tray(row)
    d.until("macOS to drop the hold", lambda: not held())
    d.expect("the row still has a checkmark", not checked(row))
    d.step("click it, then turn the feature off")
    d.tray(row)
    d.until("macOS to list the hold again", held)
    d.ctl("disable", slug)
    d.until("the hold to end with the feature", lambda: not held())
    gone_from_menu(row)
    return "macOS listed a hold on the display only while the row had its checkmark, and turning the feature off ended it"


def clear_notifications(slug):
    row = "Clear all notifications"

    def tree():
        return d.ui("dump", CENTER, 14)

    def listed():
        """Only what this check posted: macOS shows notices of its own on a fresh VM."""
        return [line for line in tree().splitlines() if "from the check" in line]

    def is_open():
        return "widget-editor-button" in tree()

    def clock():
        before = is_open()
        d.ui("item", "com.apple.MenuBarAgent", "com.apple.menuextra.clock")
        d.until("Notification Center to open or close", lambda: is_open() != before)
        time.sleep(1)

    def post(*titles):
        for title in titles:
            d.script(f'display notification "from the check" with title "{title}"')
            time.sleep(0.6)
        d.until(f"{titles[-1]} on the screen", listed)

    def empty():
        clock()
        d.shot(f"{slug}-after")
        left = listed()
        clock()
        d.same("notifications left in Notification Center", left, [])

    # The shared preparation stops it to keep the screen clear.
    subprocess.run(["launchctl", "bootstrap", f"gui/{os.getuid()}", AGENT], capture_output=True)
    d.until("Notification Center to run", lambda: tree() is not None, 15)
    time.sleep(2)
    d.enable(slug)
    d.step("post three notifications, wait until they are only in Notification Center, then post one more")
    post("One", "Two", "Three")
    d.until("the banners to leave", lambda: not listed(), 15)
    clock()
    d.expect("nothing was listed in Notification Center", listed())
    d.shot(f"{slug}-before")
    clock()
    post("Four")
    d.step("click Clear all notifications in the menu")
    d.tray(row)
    d.until("Notification Center to open by itself", is_open, 5)
    d.until("it to close again", lambda: not is_open(), 15)
    d.same("banners left on the screen", listed(), [])
    empty()
    d.step("post two more, open Notification Center and press the shortcut")
    d.ctl("hotkey", slug, HOTKEY)
    post("Five", "Six")
    clock()
    d.ui("key", FOUR, "cmd+ctrl+alt")
    d.until("the open Notification Center to be empty", lambda: not listed(), 15)
    time.sleep(1)
    d.expect("Notification Center did not stay open", is_open())
    clock()
    d.step("run it again with nothing to clear")
    d.tray(row)
    d.until("Notification Center to open and close", is_open, 5)
    d.until("it to close again", lambda: not is_open(), 15)
    d.no_alert(3)
    d.step("turn the feature off, post one more and press the shortcut")
    d.ctl("disable", slug)
    post("Seven")
    d.ui("key", FOUR, "cmd+ctrl+alt")
    time.sleep(2)
    d.expect("the shortcut still worked with the feature off", listed())
    d.ctl("hotkey", slug, "none")
    return "older notifications and a new banner were gone, Notification Center closed by itself, it stayed open when it was open before, and the shortcut did nothing once the feature was off"


def desktop_icons(slug):
    row = "Show desktop icons"
    probe = d.write(d.HOME / "Desktop/Nitfix probe.txt", "x")

    def setting(domain, key, unset):
        return d.sh("defaults", "read", domain, key, check=False) or unset

    def hidden():
        return setting("com.apple.WindowManager", "StandardHideDesktopIcons", "0") == "1"

    def finder():
        return d.sh("pgrep", "-x", "Finder", check=False)

    try:
        d.enable(slug)
        d.expect("the icons were hidden before", not hidden() and checked(row))
        d.shot(f"{slug}-1-shown")
        d.step("click Show desktop icons in the menu")
        d.tray(row)
        d.until("macOS to hide the icons", hidden)
        d.expect("the row still has a checkmark", not checked(row))
        time.sleep(1)
        d.shot(f"{slug}-2-hidden")
        d.step("click it again")
        d.tray(row)
        d.until("macOS to show the icons", lambda: not hidden())
        d.expect("the row has no checkmark", checked(row))
        d.step("hide the icons with Finder's own CreateDesktop setting, then click the row")
        d.sh("defaults", "write", d.FINDER, "CreateDesktop", "-bool", "false")
        d.sh("killall", "Finder")
        d.until("Finder to start again", finder, 15)
        time.sleep(3)  # it comes to the front, which closes any open menu
        d.expect("the row has a checkmark although Finder draws no icons", not checked(row))
        before = finder()
        d.tray(row)
        d.until("Finder to restart", lambda: finder() and finder() != before, 15)
        time.sleep(3)  # the first click after its start opens no menu
        d.same("CreateDesktop", setting(d.FINDER, "CreateDesktop", "1"), "1")
        d.expect("the row has no checkmark", checked(row))
        time.sleep(2)
        d.shot(f"{slug}-3-shown-again")
    finally:
        pathlib.Path(probe).unlink()
        subprocess.run(["defaults", "delete", d.FINDER, "CreateDesktop"], capture_output=True)
    d.ctl("disable", slug)
    gone_from_menu(row)
    return "the setting of macOS and the checkmark followed each click, and icons hidden in Finder's own settings came back too"


d.run_cases({
    "keep-awake": keep_awake,
    "clear-all-notifications": clear_notifications,
    "desktop-icons-toggle": desktop_icons,
}, "menu-bar/actions.py")
