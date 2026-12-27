"""Cut and paste, new text files, the Finder menu and ejecting disks, used the way a person uses them.

Every check reads what changed on the Mac: files, the clipboard, open documents, shells or disks.
"""
import json, pathlib, subprocess, time

import drive as d

ME = "finder/run.py"
A, C, N, V, X, Z = 0, 8, 45, 9, 7, 6
DESKTOP = d.HOME / "Desktop"
BESIDE = (120, 560)  # on the desktop, beside the window Nitfix shows on its first start


def names(folder):
    return sorted(path.name for path in folder.iterdir() if not path.name.startswith("."))


def quit(*apps):
    for app in apps:
        subprocess.run(["killall", app], capture_output=True)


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


def sidebar(name):
    """The middle of a row in the sidebar."""
    for line in d.tree().splitlines():
        if f'value="{name}"' in line and "[-]" not in line:
            x, y, w, h = d.rect(line)
            if x < 200 and w > 0:
                return x + w // 2, y + h // 2
    raise d.Failed(f"{name} is not in the sidebar")


def place(paths, container):
    return ", ".join(pathlib.Path(p).name for p in paths) if paths else f"the empty area of {pathlib.Path(container).name}"


def rows(paths=(), container=None):
    return d.titles(d.finder_menu(paths, container))


def pick(title, paths=(), container=None):
    d.step(f"right click {place(paths, container)} in Finder and click {title}")
    d.finder_pick([title], paths, container)


def absent(title, paths=(), container=None):
    shown = rows(paths, container)
    d.expect(f"{title!r} shows for {place(paths, container)}: {shown}", not any(row.startswith(title) for row in shown))
    d.step(f"right click {place(paths, container)}: no {title} row")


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


def off(slug, title, paths=(), container=None):
    d.ctl("disable", slug)
    d.step(f"turn off {slug}")
    absent(title, paths, container)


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
    return "cut files stayed until Command+V moved them; undo, a later copy and cutting text in a name worked as usual"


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


# Finder menu ------------------------------------------------------------------------------------


def new_text_file(slug):
    title = "New text file"
    f = d.fresh(slug)
    absent(title, container=f)
    on(slug)

    def made(folder, before, click):
        """Clicks the item and types a name. The new file is empty, and it is the only change."""
        click()
        fresh = d.until("a new file", lambda: set(names(folder)) - before)
        d.expect(f"new files {fresh}", len(fresh) == 1)
        d.same("size", (folder / next(iter(fresh))).stat().st_size, 0)
        renaming()
        d.ui("type", "typed")
        d.ui("key", d.RETURN)
        d.until("the typed name", lambda: set(names(folder)) - before == {"typed.txt"})
        (folder / "typed.txt").unlink()

    made(f, set(), lambda: pick(title, container=f))
    d.step("type a name: the folder has one empty file with that name")

    d.show(f)
    d.script('tell application "Finder" to set current view of front Finder window to column view')
    time.sleep(0.8)
    made(f, set(), lambda: d.ui("context", d.FINDER, 300, 375, title))
    d.step("the same in column view")

    documents = d.HOME / "Documents"
    d.show(f)
    x, y = sidebar("Documents")
    d.ui("click", x, y)
    time.sleep(1)
    made(documents, set(names(documents)), lambda: d.ui("context", d.FINDER, *d.EMPTY, title))
    d.step("click Documents in the sidebar, then the same there")

    d.script('tell application "Finder"\nactivate\nclose every Finder window\nend tell')
    time.sleep(1)
    made(DESKTOP, set(names(DESKTOP)), lambda: d.ui("context", d.FINDER, *BESIDE, title))
    d.step("the same on the desktop")

    note = d.write(f / "note.txt")
    absent(title, [note])
    without_app(lambda: absent(title, container=f))
    off(slug, title, container=f)
    return "the item made one empty .txt file in list view, column view, after a sidebar click and on the desktop, with its name ready to type"


def copy_path(slug):
    title = "Copy path"
    f = d.fresh(slug)
    a, b = d.write(f / "a b.txt"), d.write(f / "ü.txt")
    absent(title, [a])
    on(slug)

    def copied(wanted, **where):
        d.set_clipboard("before")
        pick(title, **where)
        d.until("the clipboard to change", lambda: d.clipboard() != "before")
        d.same("clipboard", d.clipboard(), wanted)

    copied(f"{a}\n{b}", paths=[a, b])
    copied(str(f), container=f)
    d.step("read the clipboard after each")
    without_app(lambda: absent(title, [a]))
    off(slug, title, [a])

    extension = "io.github.itsthangtran.nitfix.finder"
    try:
        d.sh("pluginkit", "-e", "ignore", "-i", extension)
        time.sleep(2)
        d.step("turn the Finder extension off in macOS")
        on(slug)
        absent(title, [a])
    finally:
        d.sh("pluginkit", "-e", "use", "-i", extension)
    d.until("the item after the extension is on", lambda: title in rows([a]), 25)
    d.step("turn the extension on: the item shows without starting Nitfix again")
    return "two selected files gave two full paths, one per line; the empty area gave the path of the open folder; the item waited for the Finder extension"


def shells():
    """The folders shells are running in."""
    lines = d.sh("lsof", "-a", "-d", "cwd", "-c", "zsh", "-Fn", check=False).splitlines()
    return [line[1:] for line in lines if line.startswith("n")]


def stand_in(name, bundle):
    """A small app that writes down what it is asked to open. Returns its log."""
    app, log = pathlib.Path(f"/Applications/{name}.app"), pathlib.Path(f"/tmp/{name}.log")
    log.write_text("")
    (app / "Contents/MacOS").mkdir(parents=True, exist_ok=True)
    (app / "Contents/Info.plist").write_text(
        f'<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict><key>CFBundleIdentifier</key><string>{bundle}</string>'
        f"<key>CFBundleName</key><string>{name}</string><key>CFBundleExecutable</key><string>main</string>"
        "<key>CFBundlePackageType</key><string>APPL</string></dict></plist>"
    )
    source = pathlib.Path("/tmp/stand-in.swift")
    source.write_text(
        "import AppKit\nclass Delegate: NSObject, NSApplicationDelegate {\n"
        "func application(_ app: NSApplication, open urls: [URL]) {\n"
        f'let log = FileHandle(forWritingAtPath: "{log}")!\nlog.seekToEndOfFile()\n'
        'for url in urls { log.write(Data((url.path + "\\n").utf8)) }\n}\n}\n'
        "let app = NSApplication.shared, delegate = Delegate()\napp.delegate = delegate\napp.run()\n"
    )
    d.sh("swiftc", "-swift-version", "5", "-o", app / "Contents/MacOS/main", source, timeout=120)
    d.sh("codesign", "--force", "--sign", "-", app)
    d.sh("/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister", "-f", app)
    return log


def terminal(slug):
    title = "Open in Terminal"
    f = d.fresh(slug)
    box, other, note = f / "my box", f / "other", d.write(f / "note.txt")
    box.mkdir(), other.mkdir()
    quit("Terminal")
    absent(title, [box])
    on(slug)
    pick(title, [box, other])
    d.until("a shell in both folders", lambda: {str(box), str(other)} <= set(shells()), 25)
    d.step("a new shell runs in each folder")
    quit("Terminal")
    pick(title, container=f)
    d.until("a shell in the open folder", lambda: str(f) in shells(), 25)
    d.step("a new shell runs in the open folder")
    absent("Open in", [note])

    app = pathlib.Path("/Applications/Warp.app")
    d.expect("a real Warp is installed here", not app.exists())
    log = stand_in("Warp", "dev.warp.Warp-Stable")
    try:
        d.expect("the running Terminal comes first", title in rows([box]))
        quit("Terminal")
        d.until("Terminal to end", lambda: subprocess.run(["pgrep", "-x", "Terminal"], capture_output=True).returncode)
        d.step("install a stand-in with the identifier of Warp: Terminal stays the choice while it runs")
        pick("Open in Warp", [box])
        d.until("the folder in Warp", lambda: log.read_text().splitlines() == [str(box)], 15)
        d.step("quit Terminal: the stand-in for Warp gets the folder")
    finally:
        quit("main")
        d.sh("rm", "-rf", app)
    without_app(lambda: absent(title, [box]))
    off(slug, title, [box])
    return "Terminal opened a shell in each clicked folder and in the open folder; with Terminal closed, an app with Warp's identifier got the folder"


def titles_of(bundle):
    return [window["title"] for window in json.loads(d.ui("windows", bundle, check=False) or "[]")]


def in_app(slug):
    app = pathlib.Path("/Applications/Visual Studio Code.app")
    d.expect("a real Visual Studio Code is installed here", not app.exists())
    try:
        return in_editor(slug, "Open in Visual Studio Code", stand_in("Visual Studio Code", "com.microsoft.VSCode"))
    finally:
        quit("main")
        d.sh("rm", "-rf", app)


def in_editor(slug, editor, log):
    f = d.fresh(slug)
    box, note, binary = f / "box", d.write(f / "note.txt", "hello"), d.write(f / "data.bin", b"\0\1\2")
    box.mkdir()
    d.step("install a stand-in with the identifier of Visual Studio Code, which writes down what it gets")
    absent("Open in", [note])
    d.ctl("set", slug, "null")
    on(slug)
    d.step("change no option")
    absent("Open in", [binary])
    opened = []
    for where, path in (({"paths": [note]}, note), ({"paths": [box]}, box), ({"container": f}, f)):
        pick(editor, **where)
        opened.append(str(path))
        d.until(f"{path.name} in the editor", lambda: log.read_text().splitlines() == opened, 15)
    d.step("read the log of the stand-in: it got the text file, the folder and the open folder")

    d.ctl("set", slug, json.dumps({"apps": ["com.apple.TextEdit"]}))
    d.step("choose TextEdit in the options")
    shown = rows([note])
    d.expect(f"rows after choosing TextEdit: {shown}", "Open in TextEdit" in shown and editor not in shown)
    pick("Open in TextEdit", [note])
    d.until("note.txt in TextEdit", lambda: any("note" in title for title in titles_of("com.apple.TextEdit")), 15)
    d.step("TextEdit has a window with note.txt")
    quit("TextEdit")
    absent("Open in", [binary])
    d.ctl("set", slug, json.dumps({"apps": []}))
    d.expect("the editor is not back", editor in rows([note]))
    d.step("remove every chosen app: the code editor is back")
    without_app(lambda: absent("Open in", [note]))
    off(slug, "Open in", [note])
    return "without any setup the installed code editor got a text file, a folder and the open folder; the chosen TextEdit then took its place"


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
    "finder-menu.new-text-file": new_text_file,
    "finder-menu.copy-path": copy_path,
    "finder-menu.open-in-terminal": terminal,
    "finder-menu.open-in-app": in_app,
    "eject-all-disks": eject,
}, ME)
