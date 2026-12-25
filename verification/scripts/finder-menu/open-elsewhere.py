"""Rows and services that hand the selection to another app."""
import json, subprocess, time

import drive as d
import mail_account
import shortcut
from items import absent, off, on, pick, rows

ME = "finder-menu/open-elsewhere.py"


def quit(*names):
    for name in names:
        subprocess.run(["killall", name], capture_output=True)


def shells():
    """The folders shells are running in."""
    lines = d.sh("lsof", "-a", "-d", "cwd", "-c", "zsh", "-Fn", check=False).splitlines()
    return [line[1:] for line in lines if line.startswith("n")]


def documents():
    return d.script('tell application "TextEdit" to return name of every document').split(", ")


def terminal(slug):
    f = d.fresh(slug)
    box, note = f / "my box", d.write(f / "note.txt")
    box.mkdir()
    on(slug)
    pick(["Open in Terminal"], [box])
    d.until("a shell in the folder", lambda: str(box) in shells(), 25)
    d.step("read the folder of the new shell")
    quit("Terminal")
    pick(["Open in Terminal"], container=f)
    d.until("a shell in the open folder", lambda: str(f) in shells(), 25)
    absent("Open in Terminal", [note])
    quit("Terminal")
    off(slug, "Open in Terminal", [box])
    return "Terminal opened with a shell in the clicked folder and in the open folder; no row on a file"


def terminal_service(slug):
    f = d.fresh(slug)
    box = f / "my box"
    box.mkdir()
    on(slug)
    d.service("Open in Terminal", [box])
    d.step("select my box and click Finder > Services > Open in Terminal")
    d.until("a shell in the folder", lambda: str(box) in shells(), 25)
    quit("Terminal")
    d.ctl("disable", slug)
    d.service("Open in Terminal", [box])
    time.sleep(4)
    d.expect("no shell with the service off", str(box) not in shells())
    d.step("turn it off: the service opens nothing")
    quit("Terminal")
    return "Terminal opened with a shell in the selected folder"


def folder_with(slug):
    f = d.fresh(slug)
    box, note = f / "box", d.write(f / "note.txt")
    box.mkdir()
    on(slug)
    menu = d.titles(next((r for r in rows([box]) if r["title"] == "Open Folder With"), {}).get("children", []))
    d.expect(f"apps {menu}", "Archive Utility" in menu and "Finder" not in menu)
    d.step(f"right click a folder: Open Folder With lists {', '.join(menu)}")
    d.write(box / "inside.txt", "x")
    pick(["Open Folder With", "Archive Utility"], [box])
    d.until("an archive of the folder", lambda: any(p.stem.startswith("box") and p.is_file() for p in f.iterdir()), 25)
    d.step("Archive Utility made an archive of box")
    absent("Open Folder With", [note])
    off(slug, "Open Folder With", [box])
    return f"the submenu listed {', '.join(menu)}; Archive Utility got the folder and archived it; no row on a file"


def in_app(slug):
    f = d.fresh(slug)
    note, other = d.write(f / "note.txt", "hello"), d.write(f / "data.bin", b"\0\1\2")
    on(slug, {"apps": ["com.apple.TextEdit"]})
    pick(["Open in TextEdit"], [note])
    d.until("the document", lambda: "note.txt" in documents(), 15)
    d.step("TextEdit has note.txt open")
    quit("TextEdit")
    absent("Open in", [other])
    d.sh("brew", "install", "--cask", "coteditor", timeout=200)
    d.sh("xattr", "-dr", "com.apple.quarantine", "/Applications/CotEditor.app", check=False)
    d.ctl("set", slug, json.dumps({"apps": ["com.apple.TextEdit", "com.coteditor.CotEditor"]}))
    box = f / "box"
    box.mkdir()
    for paths, container in (([note], None), ([box], None), ((), f)):
        shown = d.titles(rows(paths, container))
        d.expect(f"the editor in {shown}", "Open in CotEditor" in shown)
    d.step("add the code editor CotEditor: its row shows for a text file, a folder and the empty area")
    pick(["Open in CotEditor"], [note])
    d.until("CotEditor in front", lambda: d.ui("front") == "com.coteditor.CotEditor", 30)
    quit("CotEditor")
    off(slug, "Open in", [note])
    d.ctl("set", slug, "{}")
    return "TextEdit opened the text file and has no row for a type it cannot open; a code editor also showed for a folder and the empty area"


def open_notes_once():
    """Notes can only be shared to with a local account, which the test account for Mail replaces."""
    d.sh("open", "-a", "Notes")
    d.until("Notes", lambda: d.ui("front") == "com.apple.Notes", 20)
    time.sleep(6)
    if '"Continue"' in d.ui("texts", "com.apple.Notes", check=False):
        d.ui("press", "com.apple.Notes", "Continue", "AXButton")
        time.sleep(3)
    d.ui("key", 43, "cmd")
    time.sleep(2)
    box = next((line for line in d.ui("dump", "com.apple.Notes").splitlines() if "AXCheckBox" in line and "On My Mac" in line), None)
    if box and 'value="0"' in box:
        x, y, w, h = d.rect(box)
        d.ui("click", x + 8, y + h // 2)
        time.sleep(2)
    d.shot("notes-ready")
    print(f"  notes: {(box or 'no On My Mac setting').strip()[:160]}", flush=True)
    quit("Notes")


def note_shared(title):
    """Notes shows its share window; saving it makes a note."""
    d.until("the Notes window", lambda: any("Save" in t for t in json.loads(d.ui("texts", "Nitfix", check=False) or "[]")), 20)
    d.shot(f"share-{title}")


def share(slug):
    open_notes_once()
    f = d.fresh(slug)
    a = d.write(f / "a.txt", "shared")
    on(slug)
    menu = d.titles(next((r for r in rows([a]) if r["title"].startswith("Share") and "Notes" in d.titles(r.get("children", []))), {}).get("children", []))
    d.expect(f"services {menu}", {"AirDrop", "Mail", "Messages", "Notes"} <= set(menu))
    d.step(f"right click a file: the Share submenu lists {', '.join(menu)}")
    d.ctl("set", slug, '{"hide-airdrop":true,"hide-messages":true,"hide-mail":true}')
    less = d.titles(next(r for r in rows([a]) if r["title"].startswith("Share") and "Notes" in d.titles(r.get("children", [])))["children"])
    d.expect(f"services {less}", set(less) == set(menu) - {"AirDrop", "Mail", "Messages"})
    d.step(f"leave out AirDrop, Messages and Mail: it lists {', '.join(less)}")
    pick([next(r["title"] for r in rows([a]) if r["title"].startswith("Share") and "Notes" in d.titles(r.get("children", []))), "Notes"], [a])
    note_shared("submenu")
    d.ui("key", d.ESCAPE)
    d.ctl("disable", slug)
    d.expect("no such submenu", not any("Notes" in d.titles(r.get("children", [])) for r in rows([a]) if r["title"].startswith("Share")))
    d.step("turn it off: the submenu is gone")
    d.ctl("set", slug, "{}")
    return f"the submenu listed {', '.join(menu)}, without the three left out after the options; Notes opened its share window"


def inline_share(slug):
    open_notes_once()
    f = d.fresh(slug)
    a = d.write(f / "a.txt", "shared")
    on(slug)
    d.until("the Notes row", lambda: "Notes" in d.titles(rows([a])))
    pick(["Notes"], [a])
    note_shared("inline")
    d.ui("key", d.ESCAPE)
    d.ctl("set", slug, '{"service:com.apple.Notes.SharingExtension":false,"service:com.apple.share.Mail.compose":true}')
    shown = d.titles(rows([a]))
    d.expect(f"rows {shown}", "Mail" in shown and "Notes" not in shown)
    d.step("choose Mail instead of Notes in the options: the menu has a Mail row and no Notes row")
    off(slug, "Mail", [a])
    d.ctl("set", slug, "{}")
    return "Notes was a row of its own and opened its share window; the options swapped it for Mail"


def email(slug):
    mail_account.account()
    f = d.fresh(slug)
    note, photo, saved = d.write(f / "note.txt", "hello"), f / "photo.png", d.write(f / "saved.eml", "From: a@example.com\nSubject: Saved\n\nhello\n")
    d.ui("image", photo, 60, 40)
    on(slug)
    pick(["Email"], [note, photo])
    mail_account.attached(["note.txt", "photo.png"], "email-files")
    pick(["Email"], [saved])
    mail_account.attached(["saved.eml"], "email-saved-message")
    off(slug, "Email", [note])
    return "Mail opened one new message with both files attached; a saved .eml message was attached too, not opened"


def email_service(slug):
    mail_account.account()
    f = d.fresh(slug)
    note = d.write(f / "note.txt", "hello")
    on(slug)
    d.service("Email", [note])
    d.step("select note.txt and click Finder > Services > Email")
    mail_account.attached(["note.txt"], "email-service")
    d.ctl("disable", slug)
    d.service("Email", [note])
    time.sleep(4)
    d.clear_alerts()
    d.expect("Mail stays closed", subprocess.run(["pgrep", "-x", "Mail"], capture_output=True).returncode)
    d.step("turn it off: Mail does not open")
    return "Mail opened a new message with the selected file attached"


def run_shortcut(slug):
    shortcut.install()
    f = d.fresh(slug)
    paths = [d.write(f / "a.txt", "first"), d.write(f / "b.txt", "second")]
    on(slug)
    d.until("the shortcut in the menu", lambda: shortcut.NAME in d.titles(next((r for r in rows(paths) if r["title"] == "Run Shortcut"), {}).get("children", [])), 30)
    d.set_clipboard("before")
    pick(["Run Shortcut", shortcut.NAME], paths)
    shortcut.allow()
    d.until("both files", lambda: all(word in shortcut.copied() for word in ("first", "second")), 30)
    d.step(f"{shortcut.NAME} copies the files it gets; both are on the clipboard")
    off(slug, "Run Shortcut", paths)
    return "the submenu listed the shortcut of the Shortcuts app; it got both files and copied them"


TEXT = "See https://example.com/one and www.example.org/two, or nothing."
LINKS = ["https://example.com/one", "https://www.example.org/two"]


def select_text(f):
    note = d.write(f / "links.txt", TEXT)
    d.sh("open", "-a", "TextEdit", note)
    d.until("TextEdit", lambda: d.ui("front") == "com.apple.TextEdit" and "links.txt" in documents(), 20)
    time.sleep(0.5)
    d.ui("key", 0, "cmd")
    d.step(f"select this text in TextEdit: {TEXT}")


def text_service(title):
    d.ui("menubar", "com.apple.TextEdit", "TextEdit", "Services", title)
    d.step(f"click TextEdit > Services > {title}")


def copy_urls(slug):
    f = d.fresh(slug)
    on(slug)
    select_text(f)
    d.set_clipboard("before")
    text_service("Copy URLs")
    d.until("the clipboard to change", lambda: d.clipboard() != "before")
    d.same("clipboard", d.clipboard(), "\n".join(LINKS))
    d.ctl("disable", slug)
    d.set_clipboard("untouched")
    select_text(f)
    text_service("Copy URLs")
    time.sleep(1.5)
    d.clear_alerts()
    d.same("clipboard with the service off", d.clipboard(), "untouched")
    quit("TextEdit")
    return f"the clipboard held {' and '.join(LINKS)}"


def open_urls(slug):
    f = d.fresh(slug)
    tabs = lambda: d.script('tell application "Safari" to return URL of every tab of every window')
    d.sh("open", "-a", "Safari")
    time.sleep(3)
    on(slug)
    select_text(f)
    text_service("Open URLs")
    d.until("both pages", lambda: "example.com/one" in tabs() and "example.org/two" in tabs(), 30)
    d.step("read the open tabs of Safari")
    quit("Safari")
    d.ctl("disable", slug)
    select_text(f)
    text_service("Open URLs")
    time.sleep(3)
    d.clear_alerts()
    d.expect("Safari stays closed", subprocess.run(["pgrep", "-x", "Safari"], capture_output=True).returncode)
    d.step("turn it off: nothing opens")
    quit("TextEdit")
    return "Safari opened both links of the text"


d.run_cases({
    "finder-menu.open-in-terminal": terminal,
    "service.open-in-terminal": terminal_service,
    "finder-menu.open-folder-with": folder_with,
    "service.copy-urls": copy_urls,
    "service.open-urls": open_urls,
    "finder-menu.inline-share": inline_share,
    "finder-menu.share": share,
    "finder-menu.open-in-app": in_app,
    "finder-menu.run-shortcut": run_shortcut,
    "finder-menu.email": email,
    "service.email": email_service,
}, ME)
