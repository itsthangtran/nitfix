"""Services, clicked in Finder > Services in the menu bar, or in TextEdit for selected text."""
import binascii, hashlib, json, os, subprocess, time

import drive as d
import shortcut

ME = "services/finder-services.py"


def listing(folder):
    return sorted(str(p.relative_to(folder)) for p in folder.rglob("*") if p.name != ".DS_Store")


def on(slug, options=None):
    d.enable(slug, options)
    d.step(f"turn on {slug}" + (f" with {options}" if options else ""))


def click(title, paths):
    d.service(title, paths)
    d.step(f"select {', '.join(d.pathlib.Path(p).name for p in paths)} in Finder and click Finder > Services > {title}")


def refuses(slug, title, paths, unchanged):
    """Turned off, the service must do nothing."""
    d.ctl("disable", slug)
    before = unchanged()
    try:
        d.service(title, paths)
    except d.Failed as error:
        if "no menu row" not in str(error):
            raise
    time.sleep(1)
    d.clear_alerts()
    d.same("state with the service off", unchanged(), before)
    d.step(f"turn {slug} off: the service no longer does anything")


def copies(title, wanted, make, options=None):
    def case(slug):
        f = d.fresh(slug)
        paths = make(f)
        on(slug, options)
        d.set_clipboard("before")
        click(title, paths)
        d.until("the clipboard to change", lambda: d.clipboard() != "before", 12)
        text = d.same("clipboard", d.clipboard(), wanted(f))
        d.set_clipboard("untouched")
        refuses(slug, title, paths, d.clipboard)
        if options:
            d.ctl("set", slug, "{}")
        return f"the clipboard held {text[:160]!r}"

    return case


def files(*names):
    return lambda f: [d.write(f / name, f"text of {name}\n") for name in names]


def qr(f):
    d.ui("qr", f / "code.png", "https://example.com/service")
    return [f / "code.png"]


def tree(f):
    d.write(f / "root/z/b.txt"), d.write(f / "root/a.txt"), d.write(f / "root/.hidden")
    return [f / "root"]


def checksum(slug):
    f = d.fresh(slug)
    data = b"nitfix" * 1000
    a = d.write(f / "a.bin", data)
    names = {"sha-1": "sha1", "sha-256": "sha256", "sha-384": "sha384", "sha-512": "sha512", "md5": "md5"}
    wanted = {kind: hashlib.new(name, data).hexdigest() for kind, name in names.items()} | {"crc32": f"{binascii.crc32(data):08x}"}
    on(slug)
    for kind, sum in wanted.items():
        d.ctl("set", slug, json.dumps({"algorithm": kind}))
        d.set_clipboard("before")
        click("Copy Checksum", [a])
        d.until(kind, lambda: d.clipboard() == sum)
    d.ctl("set", slug, "{}")
    d.set_clipboard("before")
    click("Copy Checksum", [a])
    text = d.alert()
    d.expect(f"alert {text}", any("Choose the checksum" in t for t in text))
    d.shot("service-checksum")
    d.answer("Copy")
    d.until("the first choice", lambda: d.clipboard() == wanted["sha-1"])
    refuses(slug, "Copy Checksum", [a], d.clipboard)
    return "each of the six kinds copied the value Python computes; without a set kind a menu asked first"


def restore(slug):
    f = d.fresh(slug)
    a = d.write(f / "Kyoto hotel.png")
    key = "io.github.itsthangtran.nitfix.original-name"
    d.sh("xattr", "-w", key, "Screenshot 1.png", a)
    on(slug)
    click("Restore Original Name", [a])
    d.until("the earlier name", lambda: listing(f) == ["Screenshot 1.png"])
    back = f / "Screenshot 1.png"
    d.sh("xattr", "-w", key, "Other.png", back)
    refuses(slug, "Restore Original Name", [back], lambda: listing(f))
    return "Kyoto hotel.png became Screenshot 1.png again"


def touch(slug):
    f = d.fresh(slug)
    a = d.write(f / "a.txt")
    d.sh("touch", "-t", "202001010000", a)
    on(slug)
    click("Update Modified Date", [a])
    d.until("the new date", lambda: time.time() - a.stat().st_mtime < 30)
    d.sh("touch", "-t", "202001010000", a)
    refuses(slug, "Update Modified Date", [a], lambda: a.stat().st_mtime)
    return "a file dated 2020 got the current time"


def symlink(slug):
    f = d.fresh(slug)
    a = d.write(f / "a.txt")
    link = f / "Symlink - a.txt"
    on(slug)
    click("Make Symlink", [a])
    d.until("the link", link.is_symlink)
    d.same("target", os.readlink(link), str(a))
    link.unlink()
    refuses(slug, "Make Symlink", [a], lambda: listing(f))
    return "Symlink - a.txt appeared beside the file with its absolute path as target"


def unquarantine(slug):
    f = d.fresh(slug)
    a = d.write(f / "a.txt")
    mark = lambda: d.sh("xattr", "-w", "com.apple.quarantine", "0081;66000000;Safari;ID", a)
    marked = lambda: "com.apple.quarantine" in d.sh("xattr", a)
    mark()
    on(slug)
    click("Unquarantine", [a])
    d.until("no attribute", lambda: not marked())
    mark()
    refuses(slug, "Unquarantine", [a], marked)
    return "the quarantine attribute was removed"


def folder_inside(slug):
    f = d.fresh(slug)
    box = f / "box"
    box.mkdir()
    on(slug)
    click("New Folder Inside", [box])
    d.until("the folder", lambda: listing(box) == ["untitled folder"])
    d.until("editing", lambda: d.script('tell application "System Events" to tell process "Finder" to return role of (value of attribute "AXFocusedUIElement")') in ("AXTextField", "AXTextArea"))
    time.sleep(0.3)
    d.ui("type", "inner"), d.ui("key", d.RETURN)
    d.until("the typed name", lambda: listing(box) == ["inner"])
    d.step("type inner and Return, because the name is already being edited")
    refuses(slug, "New Folder Inside", [box], lambda: listing(box))
    return "a folder was created inside and took the typed name"


def text_file(slug):
    f = d.fresh(slug)
    a = d.write(f / "z.txt", "kept")
    on(slug)
    click("New Text File in Finder", [a])
    d.until("the file", lambda: "Untitled.txt" in listing(f))
    d.until("editing", lambda: d.script('tell application "System Events" to tell process "Finder" to return role of (value of attribute "AXFocusedUIElement")') in ("AXTextField", "AXTextArea"))
    time.sleep(0.3)
    d.ui("type", "notes"), d.ui("key", d.RETURN)
    d.until("the typed name", lambda: listing(f) == ["notes.txt", "z.txt"])
    d.step("type notes and Return, because the name is already being edited")
    refuses(slug, "New Text File in Finder", [a], lambda: listing(f))
    return "an empty text file was created beside the selected file and took the typed name"


def flatten(slug):
    f = d.fresh(slug)
    root = f / "root"
    d.write(root / "one/a.txt"), d.write(root / "a.txt")
    on(slug)
    click("Flatten Folder", [root])
    d.alert()
    d.answer("Flatten")
    d.until("a flat folder", lambda: listing(root) == ["a 2.txt", "a.txt"])
    d.write(root / "one/b.txt")
    refuses(slug, "Flatten Folder", [root], lambda: listing(root))
    return "after the question the nested file moved to the top as a 2.txt and the empty folder went"


def combine(slug):
    f = d.fresh(slug)
    d.write(f / "Alpha/x.txt"), d.write(f / "beta/x.txt")
    both = [f / "Alpha", f / "beta"]
    on(slug)
    click("Combine Contents of Folders", both)
    d.alert()
    d.answer("Combine")
    d.until("one folder", lambda: listing(f) == ["Alpha", "Alpha/x 2.txt", "Alpha/x.txt"])
    d.write(f / "beta/y.txt")
    refuses(slug, "Combine Contents of Folders", both, lambda: listing(f))
    return "after the question everything was in Alpha, the clash numbered, and beta was gone"


def executable(slug):
    f = d.fresh(slug)
    a = d.write(f / "run.sh", "#!/bin/sh\necho ran\n")
    on(slug)
    click("Make File Executable", [a])
    d.until("execute permission", lambda: a.stat().st_mode & 0o111)
    d.same("running it", d.sh(a), "ran")
    a.chmod(0o644)
    refuses(slug, "Make File Executable", [a], lambda: a.stat().st_mode)
    return "run.sh got execute permission and ran"


def invert(slug):
    f = d.fresh(slug)
    a, b, c = files("a.txt", "b.txt", "c.txt")(f)
    on(slug)
    click("Invert Selection in Finder", [a])
    d.until("the others selected", lambda: d.selection() == [str(b), str(c)])
    refuses(slug, "Invert Selection in Finder", [a], lambda: True)
    d.same("selection with the service off", d.selection(), [str(a)])
    return "with a.txt selected, exactly b.txt and c.txt became selected"


def hidden(slug):
    f = d.fresh(slug)
    a = d.write(f / "a.txt")
    d.write(f / ".secret")
    seen = lambda: 'value=".secret"' in d.tree()
    on(slug)
    click("Toggle Hidden Files in Finder", [a])
    d.until("the hidden file", seen)
    click("Toggle Hidden Files in Finder", [a])
    d.until("the hidden file to go", lambda: not seen())
    refuses(slug, "Toggle Hidden Files in Finder", [a], seen)
    return "the first click showed .secret and the second hid it"


def lock(title, start, end):
    def case(slug):
        f = d.fresh(slug)
        a = d.write(f / "a.txt")
        locked = lambda: "uchg" in d.sh("stat", "-f", "%Sf", a)
        d.sh("chflags", start, a)
        on(slug)
        click(title, [a])
        d.until(title, lambda: locked() == end)
        d.sh("chflags", start, a)
        refuses(slug, title, [a], locked)
        d.sh("chflags", "nouchg", a)
        return f"the Locked flag was {'set' if end else 'cleared'}"

    return case


def identical(slug):
    f = d.fresh(slug)
    a, b, c = d.write(f / "a.txt", "same"), d.write(f / "b.txt", "same"), d.write(f / "c.txt", "sane")
    on(slug)
    for other, wanted in ((b, "Identical"), (c, "Not identical")):
        click("Are Files Identical?", [a, other])
        text = d.alert()
        d.expect(f"alert {text}", wanted in text)
        d.answer("OK")
    d.ctl("disable", slug)
    d.service("Are Files Identical?", [a, b])
    time.sleep(2)
    d.shot("service-off")
    text = d.ui("texts", d.ALERTS, check=False)
    print(f"  shown with the service off: {text or 'nothing'}", flush=True)
    d.expect(f"no comparison with the service off: {text}", '"Identical"' not in text)
    d.clear_alerts()
    d.step(f"turn {slug} off and click it again: no comparison")
    return "an alert said Identical for equal contents and Not identical for others"


def compare(slug):
    f = d.fresh(slug)
    paths = [d.write(f / "a.txt", "same"), d.write(f / "b.txt", "same"), d.write(f / "c.txt", "other")]
    on(slug)
    click("Are Files Identical? (Interactive)", paths)
    shown = lambda: "\n".join(line for line in d.ui("dump", "Nitfix").splitlines() if "AXTextArea" in line)
    d.until("the grouped result", lambda: "Identical: 2 files" in shown() and "Unique: 1 file" in shown())
    d.shot("service-compare")
    d.ui("key", 13, "cmd")
    d.until("the window to close", lambda: "Identical: 2 files" not in shown())
    d.ctl("disable", slug)
    d.service("Are Files Identical? (Interactive)", paths)
    time.sleep(3)
    d.clear_alerts()
    d.expect("no comparison window with the service off", "Identical: 2 files" not in shown())
    d.step(f"turn {slug} off and click it again: no window opens")
    return "the comparison window grouped two identical files and listed one unique file"


def original(slug):
    f = d.fresh(slug)
    target = d.write(f / "deep/target.txt")
    link = f / "link.txt"
    os.symlink("deep/target.txt", link)
    on(slug)
    click("Show Symlink Original", [link])
    d.until("the target selected", lambda: d.selection() == [str(target)])
    refuses(slug, "Show Symlink Original", [link], lambda: True)
    d.same("selection with the service off", d.selection(), [str(link)])
    return "Finder showed deep/target.txt selected"


def send(verb, keeps):
    def case(slug):
        f = d.fresh(slug)
        a, to = d.write(f / "from/a.txt", "x"), f / "to"
        to.mkdir()
        before = ["from", "from/a.txt", "to"]
        on(slug)
        click(f"{verb} To…", [a])
        d.cancel_panel(verb)
        d.same("files after Cancel", listing(f), before)
        click(f"{verb} To…", [a])
        d.in_panel(to, verb)
        d.until(f"the file in {to.name}", lambda: listing(f) == sorted(["from", "to", "to/a.txt"] + (["from/a.txt"] if keeps else [])))
        refuses(slug, f"{verb} To…", [to / "a.txt"], lambda: listing(f))
        return f"the panel asked for a folder; Cancel changed nothing; choosing one {'copied' if keeps else 'moved'} the file there"

    return case


def run_shortcut(slug):
    shortcut.install()
    f = d.fresh(slug)
    paths = [d.write(f / "a.txt", "first"), d.write(f / "b.txt", "second")]
    on(slug)
    d.set_clipboard("before")
    click("Run Shortcut", paths)
    text = d.alert()
    d.expect(f"alert {text}", any("Choose the shortcut" in t for t in text))
    d.shot("service-shortcut")
    d.answer("Run")
    shortcut.allow()
    d.until("both files", lambda: all(word in shortcut.copied() for word in ("first", "second")), 30)
    d.step(f"choose {shortcut.NAME}, a shortcut that copies the files it gets; both are on the clipboard")
    d.set_clipboard("untouched")
    refuses(slug, "Run Shortcut", paths, d.clipboard)
    return "after choosing the shortcut in the question it got both files and copied them"


def uri(name):
    return lambda f: (f / name).as_uri()


d.run_cases({
    "service.copy-path": copies("Copy Path", lambda f: f"{f}/a.txt\n{f}/b.txt", files("a.txt", "b.txt")),
    "service.copy-filename": copies("Copy Filename", lambda f: "a.txt\nb.txt", files("a.txt", "b.txt")),
    "service.copy-file-url": copies("Copy File URL", uri("a b.txt"), files("a b.txt")),
    "service.copy-markdown-link": copies("Copy Markdown Link", lambda f: f"[a b.txt]({(f / 'a b.txt').as_uri()})", files("a b.txt")),
    "service.copy-file-contents": copies("Copy File Contents", lambda f: "text of a.txt\n", files("a.txt")),
    "service.scan-qr-code": copies("Scan QR Code", lambda f: "https://example.com/service", qr),
    "service.copy-folder-tree": copies("Copy Folder Tree", lambda f: "root/\n├── z/\n│   └── b.txt\n└── a.txt", tree),
    "service.copy-checksum": checksum,
    "service.restore-original-name": restore,
    "service.update-modified-date": touch,
    "service.make-symlink": symlink,
    "service.unquarantine": unquarantine,
    "service.new-folder-inside": folder_inside,
    "service.new-text-file": text_file,
    "service.flatten-folder": flatten,
    "service.combine-folders": combine,
    "service.make-executable": executable,
    "service.invert-selection": invert,
    "service.toggle-hidden-files": hidden,
    "service.lock": lock("Lock", "nouchg", True),
    "service.unlock": lock("Unlock", "uchg", False),
    "service.are-identical": identical,
    "service.are-identical-interactive": compare,
    "service.show-symlink-original": original,
    "service.move-to": send("Move", False),
    "service.copy-to": send("Copy", True),
    "service.run-shortcut": run_shortcut,
}, ME)
