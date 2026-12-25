"""Finder menu rows that create, move or copy items."""
import os, subprocess, time

import drive as d
from items import absent, off, on, pick, rows

ME = "finder-menu/move-and-copy.py"


def listing(folder):
    return sorted(str(p.relative_to(folder)) for p in folder.rglob("*") if p.name != ".DS_Store")


def holds(what, folder, wanted):
    d.until(f"{what}: {wanted}", lambda: listing(folder) == sorted(wanted))
    d.step(f"list {folder.name}: {', '.join(sorted(wanted)) or 'empty'}")


def type_name(text):
    d.until("Finder to edit the name", lambda: d.script(
        'tell application "System Events" to tell process "Finder" to return role of (value of attribute "AXFocusedUIElement")') in ("AXTextField", "AXTextArea"))
    time.sleep(0.3)
    d.ui("type", text)
    d.ui("key", d.RETURN)
    d.step(f"type {text} and Return, because the name is already being edited")


def in_panel(path, button):
    """Answers the open panel Nitfix shows."""
    d.until("the panel", lambda: d.ui("front") == "io.github.itsthangtran.nitfix" and button in d.ui("texts", "Nitfix"))
    d.shot(f"panel-{button.replace(' ', '-').lower()}")
    time.sleep(0.5)
    d.ui("key", 5, "cmd+shift")
    time.sleep(0.8)
    d.ui("type", str(path))
    time.sleep(0.5)
    d.ui("key", d.RETURN)
    time.sleep(1)
    d.ui("press", "Nitfix", button, "AXButton")
    d.step(f"go to {path.name} in the panel and click {button}")


def cancel_panel(button):
    d.until("the panel", lambda: button in d.ui("texts", "Nitfix"))
    d.ui("press", "Nitfix", "Cancel", "AXButton")
    d.step("open the panel again and cancel it")
    d.no_alert()


def new_text_file(slug):
    f = d.fresh(slug)
    seen = d.write(f / "old.md", "kept")
    on(slug)
    pick(["New Text File"], container=f)
    type_name("notes")
    holds("the new file", f, ["old.md", "notes.txt"])
    d.same("contents", (f / "notes.txt").read_text(), "")
    d.ctl("set", slug, '{"extension":"md","name":"Draft"}')
    pick(["New Text File"], container=f)
    d.until("Draft.md", lambda: (f / "Draft.md").exists())
    type_name("second")
    holds("the md file", f, ["old.md", "notes.txt", "second.md"])
    absent("New Text File", [seen])
    off(slug, "New Text File", container=f)
    d.ctl("set", slug, "{}")
    return "an empty Untitled.txt was created with its name open for typing; the options changed it to Draft.md; no row on a file"


def from_template(slug):
    f, templates = d.fresh(slug), d.fresh(slug + "-templates")
    d.write(templates / "Diary {date-fixed}.md", "# Diary")
    d.write(templates / "Kit/part {date-fixed}.txt", "part")
    on(slug, {"folder": str(templates)})
    today = time.strftime("%Y-%m-%d")
    pick(["New From Template", "Diary {date-fixed}"], container=f)
    d.until("the new file", lambda: (f / f"Diary {today}.md").exists())
    type_name("day")
    holds("the renamed copy", f, ["day.md"])
    d.same("contents", (f / "day.md").read_text(), "# Diary")
    pick(["New From Template", "Kit", "Copy Whole Folder"], container=f)
    type_name("My Kit")
    holds("the whole folder", f, ["day.md", "My Kit", f"My Kit/part {today}.txt"])
    pick(["New From Template", "Kit", "part {date-fixed}"], container=f)
    type_name("one")
    d.until("one file from a subfolder", lambda: (f / "one.txt").exists())
    d.ctl("set", slug, d.json.dumps({"folder": str(templates), "open": True}))
    pick(["New From Template", "Kit", "part {date-fixed}"], container=f)
    type_name("opened")
    d.until("TextEdit to open it", lambda: "opened.txt" in d.ui("texts", "com.apple.TextEdit"), 25)
    d.step("with Open the file after naming on, TextEdit shows opened.txt")
    subprocess.run(["killall", "TextEdit"])
    absent("New From Template", [f / "day.md"])
    off(slug, "New From Template", container=f)
    return f"the submenu nested Kit; names got {today}; the whole folder was copied; opening after naming showed the renamed file in TextEdit"


def new_folder_inside(slug):
    f = d.fresh(slug)
    folder, file = f / "box", d.write(f / "z.txt")
    folder.mkdir()
    on(slug)
    pick(["New Folder Inside"], [folder])
    type_name("inner")
    holds("the new folder", folder, ["inner"])
    absent("New Folder Inside", [file])
    off(slug, "New Folder Inside", [folder])
    return "a folder was created inside the selected one and took the typed name; no row on a file"


def make_symlink(slug):
    f = d.fresh(slug)
    a, b = d.write(f / "a.txt", "x"), f / "folder"
    b.mkdir()
    on(slug)
    pick(["Make Symlink"], [a, b])
    links = [f / "Symlink - a.txt", f / "Symlink - folder"]
    d.until("both links", lambda: all(link.is_symlink() for link in links))
    d.same("targets", [os.readlink(link) for link in links], [str(a), str(b)])
    d.until("the links selected", lambda: d.selection() == sorted(map(str, links)))
    closed = f / "closed"
    inside = d.write(closed / f"ro-{os.getpid()}.txt", "x")
    closed.chmod(0o555)
    fallback = d.HOME / "Downloads" / f"Symlink - {inside.name}"
    try:
        pick(["Make Symlink"], [inside])
        d.until("the link in Downloads", lambda: fallback.is_symlink())
        d.same("target", os.readlink(fallback), str(inside))
    finally:
        closed.chmod(0o755)
        fallback.unlink(missing_ok=True)
    off(slug, "Make Symlink", [a])
    return "two links beside the items with absolute targets, both selected; from a folder without write access the link went to Downloads"


def cut(slug):
    f = d.fresh(slug)
    a, to = d.write(f / "a.txt", "x"), f / "to"
    to.mkdir()
    on(slug)
    d.enable("finder-menu.paste")
    try:
        pick(["Cut"], [a])
        holds("nothing moved yet", f, ["a.txt", "to"])
        pick(["Paste"], [to])
        holds("after Paste", f, ["to", "to/a.txt"])
    finally:
        d.ctl("disable", "finder-menu.paste")
    off(slug, "Cut", [to / "a.txt"])
    return "Cut left the file in place until Paste on a folder moved it"


def paste(slug):
    f = d.fresh(slug)
    a, b, to = d.write(f / "a.txt", "x"), d.write(f / "b.txt", "y"), f / "to"
    d.write(to / "a.txt", "older")
    on(slug)
    d.enable("finder-menu.cut")
    try:
        absent("Paste", [to]) if "Paste" in d.titles(rows([to])) else None
        pick(["Cut"], [a, b])
        pick(["Paste"], [to])
        holds("after Paste", f, ["to", "to/a.txt", "to/a 2.txt", "to/b.txt"])
        d.same("the older file", (to / "a.txt").read_text(), "older")
        gone = [t for t in d.titles(rows([to])) if t == "Paste"]
        d.same("Paste rows once the cut is used", gone, [])
        pick(["Cut"], [to / "b.txt"])
        d.time.sleep(1.5)
        d.set_clipboard("something else")
        d.same("Paste rows after copying something else", [t for t in d.titles(rows([to])) if t == "Paste"], [])
        d.step("copy other text: the cut is cancelled and the row goes away")
        pick(["Cut"], [to / "b.txt"])
        pick(["Paste"], container=f)
        d.until("paste into the open folder", lambda: (f / "b.txt").exists() and not (to / "b.txt").exists())
    finally:
        d.ctl("disable", "finder-menu.cut")
    off(slug, "Paste", [to])
    return "Paste on a folder moved both cut files and numbered a name clash; it also works on empty area and only shows while a cut is on the clipboard"


def paste_here(slug):
    f = d.fresh(slug)
    a, b, there = d.write(f / "a.txt", "x"), d.write(f / "b.txt", "y"), d.write(f / "to/there.txt")
    on(slug)
    d.enable("finder-menu.cut")
    try:
        d.ui("copyfiles", a)
        pick(["Paste Here"], [there])
        holds("a copy", f, ["a.txt", "b.txt", "to", "to/there.txt", "to/a.txt"])
        pick(["Cut"], [b])
        pick(["Paste Here"], [there])
        holds("a move", f, ["a.txt", "to", "to/there.txt", "to/a.txt", "to/b.txt"])
        d.set_clipboard("text")
        absent("Paste Here", [there])
    finally:
        d.ctl("disable", "finder-menu.cut")
    off(slug, "Paste Here", [there])
    return "copied files were copied beside the clicked file, cut files were moved there; no row while the clipboard holds text"


def chosen(verb, keeps):
    def case(slug):
        f = d.fresh(slug)
        a, to = d.write(f / "from/a.txt", "x"), f / "to"
        to.mkdir()
        title = f"{verb} To…"
        on(slug)
        pick([title], [a])
        cancel_panel(verb)
        holds("nothing after Cancel", f, ["from", "from/a.txt", "to"])
        pick([title], [a])
        in_panel(to, verb)
        holds(f"after {verb}", f, ["from", "to", "to/a.txt"] + (["from/a.txt"] if keeps else []))
        off(slug, title, [a if keeps else to / "a.txt"])
        return f"the panel asked for a folder; Cancel changed nothing; choosing one {'copied' if keeps else 'moved'} the file there"

    return case


def saved(verb, keeps):
    def case(slug):
        f = d.fresh(slug)
        a, b, to = d.write(f / "from/a.txt", "x"), d.write(f / "from/b.txt", "y"), f / "Target"
        (to / "Sub").mkdir(parents=True)
        (to / "Sub/Deep").mkdir()
        plain = f / "Plain"
        plain.mkdir()
        title = f"{verb} To"
        options = {"folders": [str(to), str(plain)]} | ({} if keeps else {"recent": True})
        on(slug, options)
        menu = next(r for r in rows([a]) if r["title"] == title)["children"]
        d.same("folders in the submenu", [r["title"] for r in menu][:2], ["Target", "Plain"])
        d.same("Target's own rows", [r["title"] for r in menu[0]["children"]], ["Target", "Sub"])
        pick([title, "Target", "Sub"], [a])
        d.until("the file in Sub", lambda: (to / "Sub/a.txt").exists() and (f / "from/a.txt").exists() == keeps)
        pick([title, "Plain"], [b], mods="shift")
        d.until("the file in Plain", lambda: (plain / "b.txt").exists() and (f / "from/b.txt").exists() == keeps)
        d.until("Finder to show it", lambda: d.selection() == [str(plain / "b.txt")])
        d.step("Shift made Finder select the file at its new place")
        extra = ""
        if not keeps:
            c = d.write(f / "from/c.txt")
            menu = next(r for r in rows([c]) if r["title"] == title)["children"]
            recent = next((r for r in menu if r["title"] == "Recent"), {}).get("children", [])
            d.same("recent folders", [r["title"] for r in recent][:2], ["Plain", "Sub"])
            pick([title, "Recent", "Sub"], [c])
            d.until("the file in the recent folder", lambda: (to / "Sub/c.txt").exists())
            extra = "; Recent listed the last folders and worked"
        off(slug, title, [plain / "b.txt"])
        d.ctl("set", slug, "{}")
        return f"the submenu held the saved folders with direct subfolders only; picks {'copied' if keeps else 'moved'} the files; Shift showed the result{extra}"

    return case


def inline(verb, keeps):
    def case(slug):
        f = d.fresh(slug)
        a, other = d.write(f / "from/a.txt", "x"), d.write(f / "elsewhere/o.txt")
        one, two = f / "One", f / "Two"
        one.mkdir(), two.mkdir()
        on(slug, {"folders": [str(one), str(two)], f"only-from:{two}": [str(f / 'from')]})
        d.expect("both rows", {f"{verb} to One", f"{verb} to Two"} <= set(d.titles(rows([a]))))
        absent(f"{verb} to Two", [other])
        pick([f"{verb} to Two"], [a])
        d.until("the file in Two", lambda: (two / "a.txt").exists() and a.exists() == keeps)
        pick([f"{verb} to One"], [other])
        d.until("the other file in One", lambda: (one / "o.txt").exists() and other.exists() == keeps)
        item = [two / "a.txt"]
        d.spot(item)
        d.shot(f"inline-{verb.lower()}")
        d.ctl("set", slug, d.json.dumps({"folders": [str(one)], "show-icons": False}))
        entry = d.json.loads(d.ctl("finder-menu", item[0]))
        d.same("icon with folder icons off", [e.get("symbol") for e in entry], [None])
        off(slug, f"{verb} to One", item)
        d.ctl("set", slug, "{}")
        return f"rows {verb} to One and {verb} to Two sat directly in the menu; Two only for its allowed source folder; clicks {'copied' if keeps else 'moved'} the files; icons can be turned off"

    return case


def here(verb, keeps):
    def case(slug):
        f = d.fresh(slug)
        a, to = d.write(f / "from/a.txt", "x"), f / "to"
        b = d.write(f / "from/b.txt", "y")
        to.mkdir()
        title, button = f"{verb} Here…", f"{verb} Here"
        on(slug)
        pick([title], [to])
        in_panel(a, button)
        d.until("the first file", lambda: (to / "a.txt").exists() and a.exists() == keeps)
        pick([title], container=to)
        in_panel(b, button)
        d.until("the second file", lambda: (to / "b.txt").exists() and b.exists() == keeps)
        absent(title, [to / "a.txt"])
        off(slug, title, [to])
        return f"on a folder and on its empty area, the picked file was {'copied' if keeps else 'moved'} into it; no row on a file"

    return case


def new_window(slug):
    f = d.fresh(slug)
    folders = [f / "one", f / "two"]
    for folder in folders:
        folder.mkdir()
    file = d.write(f / "z.txt")
    count = 'tell application "Finder" to return count of Finder windows'
    names = 'tell application "Finder" to return name of every Finder window as text'
    d.sh("defaults", "write", "com.apple.finder", "FinderSpawnTab", "-bool", "true")
    d.step("Finder is set to open folders in tabs")
    on(slug)
    pick(["Open in New Window"], folders)
    d.until("three windows", lambda: d.script(count) == "3")
    windows = [w for w in d.json.loads(d.ui("windows", d.FINDER)) if w["title"]]
    d.same("separate windows on screen", sorted(w["title"] for w in windows), sorted([f.name, "one", "two"]))
    d.show(f)
    x, y = next((x + 40, y + h // 2) for line in d.tree().splitlines() if 'value="Documents"' in line for x, y, w, h in [d.rect(line)] if x < 200)
    d.ui("context", d.FINDER, x, y, "none", "Open in New Window")
    d.step("right click Documents in the sidebar and click Open in New Window")
    d.until("a window on Documents", lambda: "Documents" in d.script(names) and d.script(count) == "2")
    absent("Open in New Window", [file])
    off(slug, "Open in New Window", [folders[0]])
    return "two selected folders and a sidebar item each opened in their own window although Finder prefers tabs"


d.run_cases({
    "finder-menu.new-text-file": new_text_file,
    "finder-menu.new-from-template": from_template,
    "finder-menu.new-folder-inside": new_folder_inside,
    "finder-menu.make-symlink": make_symlink,
    "finder-menu.open-in-new-window": new_window,
    "finder-menu.cut": cut,
    "finder-menu.paste": paste,
    "finder-menu.paste-here": paste_here,
    "finder-menu.move-to-chosen": chosen("Move", False),
    "finder-menu.copy-to-chosen": chosen("Copy", True),
    "finder-menu.move-to": saved("Move", False),
    "finder-menu.copy-to": saved("Copy", True),
    "finder-menu.move-to-inline": inline("Move", False),
    "finder-menu.copy-to-inline": inline("Copy", True),
    "finder-menu.move-here": here("Move", False),
    "finder-menu.copy-here": here("Copy", True),
}, ME)
