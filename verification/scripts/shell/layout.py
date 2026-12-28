"""Shortcuts follow the keyboard layout, also one that changes after a feature is on. Nitfix reads it with each app switch.

Each check turns its feature on under the US layout, picks another one and switches apps. Only then it presses the keys.
These are not catalog features, so this prints PASS or FAIL and writes no evidence.
"""
import sys, time

import drive as d
from desk import TEXT, calculator, docs, keys, opened, runs, stays

US, FRENCH, DVORAK = "com.apple.keylayout.US", "com.apple.keylayout.French", "com.apple.keylayout.Dvorak"
# Where each layout has the letter, as the key of a US keyboard.
Q = {FRENCH: 0, DVORAK: 7}
W = {FRENCH: 6, DVORAK: 43}
X, V = 11, 47  # Dvorak

SELECT = """
import Carbon
import Foundation
let id = CommandLine.arguments[1]
let filter = [kTISPropertyInputSourceID as String: id] as CFDictionary
guard let found = TISCreateInputSourceList(filter, true)?.takeRetainedValue() as? [TISInputSource], let source = found.first else {
    fatalError("no layout \\(id)")
}
TISEnableInputSource(source)
let status = TISSelectInputSource(source)
RunLoop.current.run(until: Date() + 0.5)
let current = TISCopyCurrentKeyboardLayoutInputSource().takeRetainedValue()
let name = Unmanaged<CFString>.fromOpaque(TISGetInputSourceProperty(current, kTISPropertyInputSourceID)).takeUnretainedValue()
guard status == noErr, name as String == id else { fatalError("the layout is \\(name)") }
"""
TOOL = d.HOME / "v/layout"


def layout(name):
    d.sh(TOOL, name)
    time.sleep(0.5)


def turn_on(slug, name):
    layout(US)
    calculator()
    d.enable(slug)
    time.sleep(1)
    layout(name)


def command_q():
    slug = "guard-command-q"
    for name, key in Q.items():
        layout(name)
        docs(1)
        keys("cmd+", key, "cmd-")
        d.until(f"{name}: the key quits while the feature is off", lambda: not runs(TEXT))
        turn_on(slug, name)
        docs(1)
        keys("cmd+", key, "cmd-")
        stays(f"{name}: one press is ignored", lambda: runs(TEXT))
        keys("cmd+", key, "wait120", key, "cmd-")
        d.until(f"{name}: twice quits", lambda: not runs(TEXT))
        d.ctl("disable", slug)
    return "with a French and a Dvorak layout, one Command+Q was ignored and two quit"


def command_w():
    slug = "quit-on-last-window"
    for name, key in W.items():
        turn_on(slug, name)
        docs(2)
        keys("cmd+", key, "cmd-")
        d.until(f"{name}: a window closes", lambda: len(opened(TEXT)) == 1)
        stays(f"{name}: the app stays with a window left", lambda: runs(TEXT))
        keys("cmd+", key, "cmd-")
        d.until(f"{name}: the app quits with its last window", lambda: not runs(TEXT))
        d.ctl("disable", slug)
    return "with a French and a Dvorak layout, Command+W on the last window quit TextEdit"


def finder_keys():
    slug = "finder-cut-paste"
    folder = d.fresh("layout")
    box, one = folder / "box", d.write(folder / "one.txt", "one")
    box.mkdir()
    turn_on(slug, DVORAK)
    d.show(folder)
    d.select(one)
    d.ui("key", X, "cmd")
    time.sleep(0.5)
    d.show(box)
    d.ui("key", V, "cmd")
    d.until("the file to move", lambda: (box / "one.txt").exists() and not one.exists())
    d.ctl("disable", slug)
    return "with a Dvorak layout, Command+X and Command+V moved a file"


source = d.write(d.HOME / "v/layout.swift", SELECT)
d.sh("swiftc", "-swift-version", "5", "-suppress-warnings", "-o", TOOL, source, timeout=200)
d.prepare()
d.start_app()
failed = 0
try:
    for check in (command_q, command_w, finder_keys):
        if sys.argv[1:] and check.__name__ not in sys.argv[1:]:
            continue
        try:
            print(f"PASS layout.{check.__name__}  {check()}", flush=True)
        except Exception as error:
            failed = 1
            d.shot(f"fail-layout-{check.__name__}")
            print(f"FAIL layout.{check.__name__}  {type(error).__name__}: {error}", flush=True)
finally:
    layout(US)
sys.exit(failed)
