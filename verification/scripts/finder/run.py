"""Cut and paste, new text files and ejecting disks, used the way a person uses them.

Every check reads what changed on the Mac: files, the clipboard or disks.
"""
import json, pathlib, subprocess, time

import drive as d

ME = "finder/run.py"
A, C, N, V, X, Z = 0, 8, 45, 9, 7, 6
DESKTOP = d.HOME / "Desktop"


def names(folder):
    return sorted(path.name for path in folder.iterdir() if not path.name.startswith("."))


def on(slug, options=None):
    d.step(f"turn on {slug}" + (f" with {options}" if options is not None else ""))
    d.enable(slug, options)


def focus():
    """The role of what has the keyboard in Finder. A name being typed is a text field."""
    return d.script(
        'tell application "System Events" to tell process "Finder" to '
        'get value of attribute "AXRole" of (value of attribute "AXFocusedUIElement")'
    )


def renaming():
    d.until("a name being typed", lambda: focus() in ("AXTextField", "AXTextArea"))


def without_app(as_before):
    """Ends the app both ways while the feature is on. Each time macOS must behave as if it was never there."""
    running = lambda: subprocess.run(["pgrep", "-x", "nitfix"], capture_output=True).returncode == 0
    for how, end in (
        ("kill Nitfix as in a crash", lambda: d.sh("pkill", "-KILL", "-x", "nitfix")),
        ("quit Nitfix from its menu", lambda: d.tray("Quit Nitfix")),
    ):
        end()
        d.until("Nitfix to end", lambda: not running())
        time.sleep(1)
        d.step(how)
        as_before()
        d.start_app()
        time.sleep(1)


# Keys -------------------------------------------------------------------------------------------


def cut_paste(slug):
    f = d.fresh(slug)
    box, one, two = f / "box", d.write(f / "one.txt", "one"), d.write(f / "two.txt", "two")
    box.mkdir()

    def press(key, *paths):
        d.show(paths[0].parent)
        d.select(*paths)
        d.ui("key", key, "cmd")
        time.sleep(0.5)

    def paste():
        d.show(box)
        d.ui("key", V, "cmd")

    d.set_clipboard("untouched")
    press(X, one)
    d.same("clipboard after Command+X with the feature off", d.clipboard(), "untouched")
    d.step("off: Command+X on a file changes nothing")

    on(slug)
    press(X, one, two)
    d.expect("cutting moved the files already", {"one.txt", "two.txt"} <= set(names(f)))
    d.step("select one.txt and two.txt and press Command+X: both stay where they are")
    paste()
    d.until("both files in box", lambda: names(box) == ["one.txt", "two.txt"])
    d.same("the first folder", names(f), ["box"])
    d.same("contents", (box / "one.txt").read_text() + (box / "two.txt").read_text(), "onetwo")
    d.step("open box and press Command+V: both files moved there with their contents")
    d.ui("key", Z, "cmd")
    d.until("undo to move them back", lambda: names(f) == ["box", "one.txt", "two.txt"] and not names(box))
    d.step("press Command+Z: both are back")

    press(X, one)
    press(C, two)
    paste()
    d.until("a copy of two.txt", lambda: names(box) == ["two.txt"])
    d.same("the first folder", names(f), ["box", "one.txt", "two.txt"])
    d.step("cut one.txt, then copy two.txt and paste: two.txt is copied and one.txt stays")

    def by_key(_):
        d.select(two)
        d.ui("key", C, "cmd")

    def click_menu(what):
        place = d.script(
            f'tell application "System Events" to tell process "Finder"\nset one to {what}\n'
            "set {x, y} to position of one\nset {w, h} to size of one\nreturn ((x + w div 2) as text) & \" \" & (y + h div 2)\nend tell"
        )
        d.ui("click", *place.split())

    def by_menu(_):
        d.select(two)
        click_menu('menu bar item "Edit" of menu bar 1')
        time.sleep(0.3)  # nobody is faster in a menu
        click_menu('(first menu item of menu 1 of menu bar item "Edit" of menu bar 1 whose name starts with "Copy")')

    def by_right_click(row):
        d.ui("context", d.FINDER, *row, "Copy*")

    def by_another_app(_):
        d.sh("open", "-a", "TextEdit")
        d.until("TextEdit in front", lambda: d.ui("front") == "com.apple.TextEdit")
        d.script("on run argv\nset the clipboard to (POSIX file (item 1 of argv))\nend run", two)

    # It comes forward when it starts, also in the background, so that is over before the keys.
    d.sh("open", "-a", "TextEdit")
    d.until("TextEdit in front", lambda: d.ui("front") == "com.apple.TextEdit", 20)
    time.sleep(2)
    for copy in (by_key, by_menu, by_right_click, by_another_app):
        (box / "two.txt").unlink(missing_ok=True)
        # A cut waits three seconds for its copy. Any later this proves nothing.
        for turn in range(3):
            d.show(f)
            row = d.row_of("two.txt")
            d.select()
            d.set_clipboard("untouched")
            started = time.time()
            d.ui("key", X, "cmd")
            copy(row)
            took = time.time() - started
            if took < 2.8:
                break
            time.sleep(3)
        d.expect(f"the copy {copy.__name__} came too late, after {took:.1f} s", took < 2.8)
        time.sleep(0.5)
        paste()
        d.until(f"a copy of two.txt {copy.__name__}", lambda: names(box) == ["two.txt"])
        time.sleep(1)
        d.expect(f"two.txt moved after a cut of nothing and a copy {copy.__name__}", two.exists())
    d.step("press Command+X with nothing selected, copy two.txt within three seconds, by key, from the Edit menu, with a right click and in another app, and paste: each time it is copied and stays")
    (box / "two.txt").unlink()

    press(X, two)
    click_menu('menu bar item "Edit" of menu bar 1')
    time.sleep(0.5)
    d.ui("key", d.ESCAPE)
    d.sh("open", "-a", "TextEdit")
    d.until("TextEdit in front", lambda: d.ui("front") == "com.apple.TextEdit")
    time.sleep(0.5)
    paste()
    d.until("two.txt to move", lambda: names(box) == ["two.txt"] and not two.exists())
    (box / "two.txt").rename(two)
    d.sh("killall", "TextEdit", check=False)
    d.step("cut two.txt, open a menu, switch to another app and back, and paste: it moves")

    probe = d.write(DESKTOP / "cut-probe.txt", "probe")
    d.script('tell application "Finder"\nactivate\nclose every Finder window\nend tell')
    time.sleep(1)
    d.select(probe)
    d.ui("key", X, "cmd")
    time.sleep(0.5)
    paste()
    d.until("the file to leave the desktop", lambda: "cut-probe.txt" in names(box) and not probe.exists())
    (box / "cut-probe.txt").unlink()
    d.step("cut a file on the desktop and paste it: it moves")

    d.show(f)
    d.select(one)
    d.ui("key", d.RETURN)
    renaming()
    d.ui("key", A, "cmd")
    d.ui("key", X, "cmd")
    d.until("the name on the clipboard", lambda: d.clipboard() == "one.txt")
    d.ui("key", d.ESCAPE)
    d.expect("one.txt lost its name", one.exists())
    d.step("press Command+X while typing a name: it cuts the text")

    def nothing_cut():
        d.set_clipboard("untouched")
        press(X, one)
        d.same("clipboard", d.clipboard(), "untouched")
        (box / "two.txt").unlink(missing_ok=True)
        press(C, two)
        paste()
        d.until("a copy of two.txt", lambda: names(box) == ["two.txt"])
        d.expect("two.txt moved instead of being copied", two.exists())
        d.step("Command+X on a file changes nothing, and a copied file still pastes as a copy")

    without_app(nothing_cut)
    d.ctl("disable", slug)
    d.step("turn it off")
    nothing_cut()
    return "cut files stayed until Command+V moved them, also from the desktop and after a menu and another app; a copy after Command+X with nothing selected stayed a copy; undo, a later copy and cutting text in a name worked as usual"


def new_file(slug):
    f = d.fresh(slug)

    def press(show=True):
        if show:
            d.show(f)
        d.ui("key", N, "alt")

    press()
    time.sleep(1.5)
    d.same("the folder with the feature off", names(f), [])
    d.step("off: Option+N in an empty folder makes nothing")

    on(slug)
    press()
    d.until("a new file", lambda: names(f) == ["untitled.txt"])
    d.same("size", (f / "untitled.txt").stat().st_size, 0)
    renaming()
    d.shot(slug)
    d.ui("type", "note")
    d.ui("key", d.RETURN)
    d.until("the typed name", lambda: names(f) == ["note.txt"])
    d.step("press Option+N, type note and press Return: the folder has an empty note.txt")
    for wanted in (["note.txt", "untitled.txt"], ["note.txt", "untitled 2.txt", "untitled.txt"]):
        press()
        d.until("another file", lambda: names(f) == wanted)
        renaming()
        d.ui("key", d.ESCAPE)
    d.step("press Option+N twice more: untitled.txt and untitled 2.txt, nothing is replaced")

    press()
    d.until("a name being typed", lambda: len(names(f)) == 4)
    renaming()
    press(show=False)
    time.sleep(1.5)
    d.same("files after Option+N in a name", len(names(f)), 4)
    d.ui("key", d.ESCAPE)
    d.step("press Option+N while typing a name: no other file")

    before = set(names(DESKTOP))
    d.script('tell application "Finder"\nactivate\nclose every Finder window\nend tell')
    time.sleep(1)
    press(show=False)
    made = d.until("a file on the desktop", lambda: set(names(DESKTOP)) - before)
    renaming()
    d.ui("key", d.ESCAPE)
    time.sleep(0.5)
    for name in made:
        (DESKTOP / name).unlink()
    d.step("close every window and press Option+N: the file is on the desktop")

    def nothing_made():
        press()
        time.sleep(1.5)
        d.same("files after Option+N", len(names(f)), 4)
        d.step("Option+N makes nothing")

    without_app(nothing_made)
    d.ctl("disable", slug)
    d.step("turn it off")
    nothing_made()
    return "Option+N made an empty numbered .txt file in the open folder or on the desktop, with its name ready to type"


# Disks ------------------------------------------------------------------------------------------


def eject(slug):
    row = "Eject all disks"
    f = d.fresh(slug)
    disks = [pathlib.Path("/Volumes") / name for name in ("NitfixOne", "NitfixTwo")]
    mounted = lambda: [disk.name for disk in disks if disk.exists()]
    d.expect("no row in the menu while off", row not in d.titles(json.loads(d.tray())))
    on(slug)
    for disk in disks:
        d.sh("hdiutil", "create", "-size", "5m", "-fs", "HFS+", "-volname", disk.name, f / f"{disk.name}.dmg")
        d.sh("hdiutil", "attach", f / f"{disk.name}.dmg")
    d.same("disks before", mounted(), ["NitfixOne", "NitfixTwo"])
    d.tray(row)
    d.until("both disks to go", lambda: not mounted(), 20)
    # macOS lets go of an image a moment after its volume is gone.
    d.until("both disk images to detach", lambda: not any(f"{disk.name}.dmg" in d.sh("hdiutil", "info") for disk in disks), 10)
    d.no_alert()
    d.step(f"attach two disk images and click {row} in the menu: both are gone")
    d.tray(row)
    shown = d.alert()
    d.expect(f"the alert says {shown}", any("No external disk is connected" in text for text in shown))
    d.shot("no-disk")
    d.answer("OK")
    d.step("click it again with no disk: an alert says that no external disk is connected")
    d.ctl("disable", slug)
    d.expect("the row is still in the menu", row not in d.titles(json.loads(d.tray())))
    d.step("turn it off: the row is gone")
    return "both disk images were ejected at once, and without a disk the app said so"


d.run_cases({
    "finder-cut-paste": cut_paste,
    "option-n-new-file": new_file,
    "eject-all-disks": eject,
}, ME)
