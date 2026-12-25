"""Makes a shortcut in the Shortcuts app that copies the files it gets.

It is built by hand because signing a shortcut file needs iCloud, and one written to the database
does not show in `shortcuts list`, which Nitfix reads.
"""
import subprocess, time

import drive as d

APP = "com.apple.shortcuts"
NAME = "Nitfix Check"


def names():
    return d.sh("shortcuts", "list", check=False).splitlines()


def install():
    if NAME in names():
        return
    subprocess.run(["killall", "Shortcuts"], capture_output=True)
    time.sleep(1)
    d.sh("open", "-a", "Shortcuts")
    d.until("Shortcuts", lambda: d.ui("front") == APP, 20)
    time.sleep(3)
    d.ui("key", 45, "cmd")
    time.sleep(3)
    d.ui("click", 870, 104)
    d.ui("type", "Copy to Clipboard")
    time.sleep(3)
    d.ui("double", 817, 151)
    time.sleep(2)
    d.ui("click", 164, 124)  # the empty Content of the action opens a list
    time.sleep(1.5)
    d.shot("shortcut-content")
    d.ui("click", 194, 228)  # Shortcut Input
    time.sleep(1.5)
    d.ui("double", 160, 56)  # the title
    d.ui("key", 0, "cmd")
    d.ui("type", NAME)
    d.ui("key", d.RETURN)
    time.sleep(1.5)
    d.shot("shortcut-made")
    d.until("the shortcut", lambda: NAME in names(), 20)
    subprocess.run(["killall", "Shortcuts"], capture_output=True)


def allow():
    """macOS asks once whether the shortcut may pass on the files."""
    end = time.time() + 12
    while time.time() < end:
        if '"Always Allow"' in d.ui("texts", "Shortcuts", check=False):
            time.sleep(0.6)
            d.shot("shortcut-allow")
            d.ui("press", "Shortcuts", "Always Allow", "AXButton")
            d.step("click Always Allow in the question macOS shows the first time")
            return
        time.sleep(0.5)


def copied():
    """The text of every item on the clipboard."""
    script = 'ObjC.import("AppKit"); $.NSPasteboard.generalPasteboard.pasteboardItems.js.map(i => ObjC.unwrap(i.stringForType("public.utf8-plain-text")) || "").join("|")'
    return d.sh("osascript", "-l", "JavaScript", "-e", script, check=False)
