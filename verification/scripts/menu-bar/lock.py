"""Cleaning mode and Cat mode, started from the menu and from a shortcut."""
import json, subprocess, time

import drive as d

EDITOR = "com.apple.TextEdit"
A, Q, TAB, UP_ARROW, FIVE, THREE, SPACE, SIX = 0, 12, 48, 126, 23, 20, 49, 22
VOLUME_UP = 0
SCROLL, MODIFIER = "22", "12"


def text():
    return d.script(f'tell application id "{EDITOR}" to get text of front document')


def covers():
    return json.loads(d.ui("covers", "Nitfix"))


def volume():
    return int(d.script("output volume of (get volume settings)"))


def scrolled():
    """Where the document is scrolled to, from 0 to 1."""
    lines = [line for line in d.ui("dump", EDITOR).splitlines() if "AXScrollBar" in line and "value=" in line]
    return float(lines[0].split('value="')[1].split('"')[0])


def everything():
    """What hands and a cloth can do to a Mac."""
    d.ui("type", "leak")
    d.ui("click", 400, 300)
    d.ui("scroll", 400, 300, 400)
    d.ui("media", VOLUME_UP)
    d.ui("gestures")
    d.ui("key", TAB, "cmd")
    d.ui("key", UP_ARROW, "ctrl")
    d.ui("key", Q, "cmd")


def pictures():
    return len(list((d.HOME / "Desktop").glob("*.png")))


def spotlight():
    return bool(json.loads(d.ui("visible", "Siri")))  # which owns the search window in macOS 27


def kept_awake():
    return bool((d.states()["keep-awake"].get("options") or {}).get("session"))


def shortcuts():
    """What a shortcut of macOS, of Spotlight and of Nitfix itself does: a picture, a window, the Mac kept awake."""
    before = pictures(), kept_awake()
    d.ui("key", SPACE, "cmd")
    time.sleep(3)
    opened = spotlight()
    d.shot(f"spotlight-{opened}")
    if opened:
        d.ui("key", d.ESCAPE)
        d.ui("key", d.ESCAPE)
    d.ui("key", SIX, "cmd+ctrl+alt")
    d.ui("key", THREE, "cmd+shift")
    time.sleep(8)  # the thumbnail delays the file
    return pictures() > before[0], opened, kept_awake() != before[1]


def reaching_apps(work):
    """The types of events that got past Nitfix during `work`."""
    listener = subprocess.Popen([d.UI, "listen", "5"], stdout=subprocess.PIPE, text=True)
    listener.stdout.readline()
    work()
    return {row["title"] for row in json.loads(listener.communicate()[0])}


def locked():
    return bool(covers())


def unlock():
    d.ui("commands", 6)
    d.until("the lock to end", lambda: not locked(), 3)


def types_again():
    before = text()
    d.script(f'tell application id "{EDITOR}" to activate')
    d.until("TextEdit in front", lambda: d.ui("front") == EDITOR)
    d.ui("type", "z")
    d.until("typing to work again", lambda: text() != before and len(text()) == len(before) + 1)


def mode(slug, title, black):
    page = d.write(d.fresh("lock") / "page.txt", "line\n" * 400)
    d.sh("open", "-b", EDITOR, page)
    d.until("the page", lambda: d.ui("front") == EDITOR and "line" in text(), 20)
    d.script(f'tell application id "{EDITOR}" to set bounds of window 1 to {{100, 100, 800, 600}}')
    d.script("set volume output volume 30")
    time.sleep(1)

    d.step("without a lock, scroll, press volume up and post trackpad events, to see that they do reach apps")
    seen = reaching_apps(lambda: (d.ui("scroll", 400, 300, 400), d.ui("media", VOLUME_UP), d.ui("gestures"), d.ui("type", "a"), d.ui("commands", 1)))
    d.expect(f"the control saw only {seen}", {SCROLL, MODIFIER, "14", "29", "30", "10"} <= seen)
    d.expect("the page did not scroll", scrolled() > 0)
    d.expect("volume up did nothing", volume() > 30)

    d.step("press Command+Shift+3, Command+Space and the shortcut of another Nitfix action, first without a lock")
    d.enable("keep-awake")
    d.ctl("hotkey", "keep-awake", "cmd+ctrl+alt+6")
    d.same("picture, Spotlight and Nitfix action without a lock", shortcuts(), (True, True, True))
    d.script(f'tell application id "{EDITOR}" to activate')
    d.until("TextEdit in front", lambda: d.ui("front") == EDITOR)

    d.enable(slug)
    before = text(), scrolled(), volume(), d.ui("front")
    d.step(f"click {title} in the menu, then type, click, scroll, swipe and press volume up, Command+Tab, Control+Up and Command+Q")
    d.tray(title)
    d.until("the lock", locked, 5)
    time.sleep(0.5)
    d.shot(f"{slug}-1-locked")
    shown, screens = covers(), json.loads(d.ui("screens"))
    if black:
        sizes = lambda rows, w, h: sorted((row[w], row[h]) for row in rows)
        d.same("covers", sizes([one["at"] for one in shown], "Width", "Height"), sizes(screens, "w", "h"))
        d.expect("the display may sleep", "PreventUserIdleDisplaySleep" in "".join(line for line in d.sh("pmset", "-g", "assertions").splitlines() if "nitfix" in line))
    else:
        d.same("notices", len(shown), 1)
        d.expect("the notice covers the screen", shown[0]["at"]["Width"] < 600)
    d.same("events that reached apps", reaching_apps(everything), set())
    d.same("text, scroll position, volume and app in front", (text(), scrolled(), volume(), d.ui("front")), before)

    d.same("picture, Spotlight and Nitfix action during the lock", shortcuts(), (False, False, False))
    d.ctl("hotkey", "keep-awake", "none")
    d.ctl("disable", "keep-awake")

    d.step("press Command five times and once more after a pause, then five times with another key before the sixth")
    d.ui("commands", 5)
    time.sleep(2.2)
    d.ui("commands", 1)
    time.sleep(2.2)
    d.ui("commands", 5)
    d.ui("key", A)
    d.ui("commands", 1)
    time.sleep(1)
    d.expect("it ended too early", locked())

    d.step("hold Q down, press Command six times, and let Q repeat with Command as if a cat sat on both")
    time.sleep(2.2)
    d.ui("down", Q)
    unlock()
    for _ in range(5):
        d.ui("down", Q, "cmd", "repeat")
    d.ui("up", Q)
    time.sleep(1)
    d.same("the text after the lock", text(), before[0])
    d.shot(f"{slug}-2-unlocked")
    types_again()

    d.step("start it with a shortcut and end it: no key may stay stuck")
    d.ctl("hotkey", slug, "cmd+ctrl+alt+5")
    d.ui("key", FIVE, "cmd+ctrl+alt")
    d.until("the lock from the shortcut", locked, 5)
    unlock()
    types_again()

    d.step("open a password field during the lock, then try to start it during one")
    d.tray(title)
    d.until("the lock", locked, 5)
    field = subprocess.Popen([d.UI, "secure", "20"], stdout=subprocess.PIPE, text=True)
    field.stdout.readline()
    d.until("the lock to end for the password field", lambda: not locked(), 4)
    d.tray(title)
    said = d.alert()
    d.expect(f"the alert says {said}", any("password" in line for line in said))
    d.expect("it locked anyway", not locked())
    d.answer("OK")
    field.kill()
    field.wait()
    types_again()

    d.step("turn it off, and the row leaves the menu")
    d.ctl("hotkey", slug, "none")
    d.ctl("disable", slug)
    d.expect("the row is still in the menu", title not in d.titles(json.loads(d.tray())))
    d.script(f'tell application id "{EDITOR}" to quit saving no')
    return "nothing typed, clicked, scrolled or swiped reached an app, no shortcut of macOS or Nitfix worked, only six quick presses of Command ended the lock, a key held through the end stayed silent, and a password field ended or refused it"


d.run_cases({
    "cleaning-mode": lambda slug: mode(slug, "Cleaning mode", True),
    "cat-mode": lambda slug: mode(slug, "Cat mode", False),
}, "menu-bar/lock.py")
