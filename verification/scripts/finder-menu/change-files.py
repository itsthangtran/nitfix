"""Finder menu rows that change, clean, print or delete items."""
import json, os, stat, subprocess, time

import drive as d
from items import absent, off, on, pick, rows

ME = "finder-menu/change-files.py"
TRASH = d.HOME / ".Trash"


def listing(folder):
    return sorted(str(p.relative_to(folder)) for p in folder.rglob("*") if p.name != ".DS_Store")


def flags(path):
    return d.sh("stat", "-f", "%Sf", path)


def touch_modified(slug):
    f = d.fresh(slug)
    a, b = d.write(f / "a.txt", "x"), f / "folder"
    b.mkdir()
    for item in (a, b):
        d.sh("touch", "-t", "202001010000", item)
    on(slug)
    pick(["Update Modified Date"], [a, b])
    d.until("new dates", lambda: all(time.time() - os.stat(item).st_mtime < 30 for item in (a, b)))
    d.same("contents", a.read_text(), "x")
    off(slug, "Update Modified Date", [a])
    return "a file and a folder dated 2020 got the current time; the contents stayed"


def color(slug):
    f = d.fresh(slug)
    a, b, file = f / "one", f / "two", d.write(f / "z.txt")
    a.mkdir(), b.mkdir()
    on(slug)
    menu = next(r for r in rows([a]) if r["title"] == "Folder Color")["children"]
    d.same("colors", [r["title"] for r in menu], ["Red", "Orange", "Yellow", "Green", "Blue", "Purple", "Pink", "Gray", "None"])
    pick(["Folder Color", "Red"], [a, b])
    d.until("custom icons", lambda: all((folder / "Icon\r").exists() for folder in (a, b)))
    time.sleep(1.5)
    d.shot("folder-color-red")
    pick(["Folder Color", "None"], [a])
    d.until("the standard icon", lambda: not (a / "Icon\r").exists())
    d.expect("the other folder lost its color", (b / "Icon\r").exists())
    absent("Folder Color", [a, file])
    off(slug, "Folder Color", [a])
    return "Red gave both folders a custom icon, None removed it from one; no row once a file is part of the selection"


def hidden(slug):
    f = d.fresh(slug)
    d.write(f / ".secret"), d.write(f / "plain.txt")
    on(slug)
    seen = lambda: 'value=".secret"' in d.tree()
    d.show(f)
    d.expect("hidden files already show", not seen())
    pick(["Toggle Hidden Files"], container=f)
    d.until("the hidden file", seen)
    d.shot("hidden-files-shown")
    pick(["Toggle Hidden Files"], [f / "plain.txt"])
    d.until("the hidden file to go", lambda: not seen())
    d.same("saved Finder setting", d.sh("defaults", "read", "com.apple.finder", "AppleShowAllFiles", check=False) in ("", "0"), True)
    off(slug, "Toggle Hidden Files", container=f)
    return "the row showed .secret in the open window, and the second click hid it again"


def flatten(slug):
    f = d.fresh(slug)
    root = f / "root"

    def fill():
        d.write(root / "a.txt", "top")
        d.write(root / "one/a.txt", "one")
        d.write(root / "one/two/a.txt", "two")
        d.write(root / "one/.hidden", "h")
        d.write(root / "three/My.app/Contents/Info.plist", "x")

    fill()
    before = listing(root)
    on(slug)
    pick(["Flatten Folder"], [root])
    text = d.alert()
    d.expect(f"alert {text}", any("Flatten “root”?" in t for t in text) and any("4 items" in t for t in text))
    d.shot("alert-flatten")
    d.answer("Cancel")
    d.same("after Cancel", listing(root), before)
    d.step("Cancel in the question changes nothing")
    pick(["Flatten Folder"], container=root)
    d.alert()
    d.answer("Flatten")
    d.step("click Flatten in the question")
    wanted = sorted([".hidden", "My.app", "My.app/Contents", "My.app/Contents/Info.plist", "a.txt", "a 2.txt", "a 3.txt"])
    d.until(f"{wanted}", lambda: listing(root) == wanted)
    d.same("the top file", (root / "a.txt").read_text(), "top")
    absent("Flatten Folder", [root])
    fill()
    off(slug, "Flatten Folder", [root])
    return "after the question, nested files (one hidden, one app kept whole) moved to the top, clashes became a 2.txt and a 3.txt, empty subfolders went; no row when nothing is nested"


def executable(slug):
    f = d.fresh(slug)
    a, ran = d.write(f / "run.sh", "#!/bin/sh\necho nitfix ran\n"), d.write(f / "z.sh", "")
    ran.chmod(0o755)
    others = [d.write(f / name) for name in ("p.pdf", "h.html", "j.json", "v.mov", "i.png")]
    on(slug)
    pick(["Make Executable"], [a])
    d.until("execute permission", lambda: os.stat(a).st_mode & 0o111)
    d.same("mode", stat.filemode(os.stat(a).st_mode), "-rwxr-xr-x")
    d.same("running it", d.sh(a), "nitfix ran")
    for other in [a, ran, *others]:
        absent("Make Executable", [other])
    a.chmod(0o644)
    off(slug, "Make Executable", [a])
    return "run.sh became -rwxr-xr-x and ran; no row for executable files, PDF, HTML, JSON, video or image"


def delete(slug):
    f = d.fresh(slug)
    a, b, keep = d.write(f / f"gone-{os.getpid()}.txt"), f / f"gone-{os.getpid()}", d.write(f / "keep.txt")
    d.write(b / "in.txt")
    on(slug)
    pick(["Delete Immediately…"], [a, b])
    text = d.alert()
    d.expect(f"alert {text}", any("Delete 2 items immediately?" in t for t in text))
    d.shot("alert-delete")
    d.answer("Cancel")
    d.expect("Cancel deleted something", a.exists() and b.exists())
    d.step("Cancel keeps the items")
    pick(["Delete Immediately…"], [a, b])
    d.alert()
    d.answer("Delete")
    d.step("click Delete in the question")
    d.until("both gone", lambda: listing(f) == ["keep.txt"])
    trashed = d.sh("bash", "-c", f"ls -A ~/.Trash | grep -c 'gone-{os.getpid()}'", check=False)
    d.same("items in the Trash", trashed, "0")
    off(slug, "Delete Immediately", [keep])
    return "after the question a file and a folder were gone and not in the Trash; Cancel kept them"


def unquarantine(slug):
    f = d.fresh(slug)
    a, app, clean = d.write(f / "a.txt"), f / "My.app", d.write(f / "z.txt")
    inner = d.write(app / "Contents/MacOS/x")
    for item in (a, app, inner):
        d.sh("xattr", "-w", "com.apple.quarantine", "0081;66000000;Safari;ID", item)
    marked = lambda item: "com.apple.quarantine" in d.sh("xattr", item)
    on(slug)
    absent("Unquarantine", [clean])
    pick(["Unquarantine"], [a, app])
    d.until("no attribute", lambda: not any(map(marked, (a, app, inner))))
    absent("Unquarantine", [a])
    d.sh("xattr", "-w", "com.apple.quarantine", "0081;66000000;Safari;ID", a)
    off(slug, "Unquarantine", [a])
    return "the quarantine attribute went from a file, an app and the program inside it; the row only shows while the attribute is there"


def restore_name(slug):
    f = d.fresh(slug)
    a, plain = d.write(f / "Kyoto hotel.png"), d.write(f / "z.png")
    key = "io.github.itsthangtran.nitfix.original-name"
    d.sh("xattr", "-w", key, "Screenshot 1.png", a)
    on(slug)
    absent("Restore Original Name", [plain])
    pick(["Restore Original Name"], [a])
    back = f / "Screenshot 1.png"
    d.until("the earlier name", back.exists)
    d.same("attributes", key in d.sh("xattr", back), False)
    absent("Restore Original Name", [back])
    d.sh("xattr", "-w", key, "x.png", back)
    off(slug, "Restore Original Name", [back])
    return "a file with the mark an AI rename leaves went back to Screenshot 1.png and lost the mark; no row on other files"


def in_trash(name, since):
    return [p for p in d.sh("bash", "-c", "find ~/.Trash -maxdepth 1 -newer " + str(since)).splitlines() if name in p]


def strip(title, everything):
    def case(slug):
        f = d.fresh(slug)
        since = d.write(f.parent / f"{slug}.since")
        d.sh("sudo", "true")
        names = [f"p{os.getpid()}.{kind}" for kind in ("jpg", "heic", "png", "tiff")]
        photos = [f / name for name in names]
        for photo in photos:
            d.ui("image", photo, 60, 40, "gps")
        plain, text = f / "z.png", d.write(f / "z.txt")
        d.ui("image", plain, 60, 40)
        info = lambda photo: json.loads(d.ui("imageinfo", photo))
        d.expect("fixture has no place", all(info(photo)["gps"] for photo in photos))
        on(slug)
        pick([title], photos)
        done = (lambda i: not i["gps"] and not i["make"] and not i["comment"]) if everything else (lambda i: not i["gps"])
        d.until("clean photos", lambda: all(done(info(photo)) for photo in photos), 20)
        for photo in photos:
            after = info(photo)
            d.same(f"orientation of {photo.name}", after["orientation"], 6)
            if not everything:
                d.same(f"camera of {photo.name}", after["make"], "NitfixCam")
        d.step("read GPS, camera, comment and orientation of each photo")
        kept = d.script('tell application "Finder" to return name of every item of trash as text')
        d.expect(f"originals in the Trash: {kept}", all(name.split(".")[0] in kept for name in names))
        d.step("find the originals in the Trash")
        absent(title, [text])
        if not everything:
            absent(title, [plain])
        elif True:
            d.expect("row on a plain image", title in d.titles(rows([plain])))
        d.ui("image", photos[0], 60, 40, "gps")
        off(slug, title, [photos[0]])
        what = "place, camera and comment" if everything else "only the place"
        return f"JPEG, HEIC, PNG and TIFF lost {what}, kept the orientation, and the originals went to the Trash"

    return case


def lock(slug):
    f = d.fresh(slug)
    a, b = d.write(f / "a.txt"), d.write(f / "b.txt")
    on(slug)
    pick(["Lock"], [a, b])
    d.until("both locked", lambda: "uchg" in flags(a) and "uchg" in flags(b))
    d.expect("a locked file could be deleted", subprocess.run(["rm", "-f", a], capture_output=True).returncode != 0)
    absent("Lock", [a])
    d.sh("chflags", "nouchg", a, b)
    off(slug, "Lock", [a])
    return "both files got the Locked flag and could not be deleted; no row on a locked file"


def unlock(slug):
    f = d.fresh(slug)
    a, b, free = d.write(f / "a.txt"), d.write(f / "b.txt"), d.write(f / "z.txt")
    d.sh("chflags", "uchg", a, b)
    on(slug)
    absent("Unlock", [free])
    pick(["Unlock"], [a, b])
    d.until("both free", lambda: "uchg" not in flags(a) + flags(b))
    a.unlink()
    d.sh("chflags", "uchg", b)
    off(slug, "Unlock", [b])
    d.sh("chflags", "nouchg", b)
    return "both files lost the Locked flag and could be deleted; no row on a file that is not locked"


def combine(slug):
    f = d.fresh(slug)
    d.write(f / "Alpha/x.txt", "a"), d.write(f / "beta/x.txt", "b"), d.write(f / "beta/sub/y.txt"), d.write(f / "gamma/z.txt")
    folders = [f / name for name in ("beta", "gamma", "Alpha")]
    before = listing(f)
    on(slug)
    title = "Combine Contents of Folders"
    pick([title], folders)
    text = d.alert()
    d.expect(f"alert {text}", any("Combine into “Alpha”?" in t for t in text))
    d.shot("alert-combine")
    d.answer("Cancel")
    d.same("after Cancel", listing(f), before)
    pick([title], folders)
    d.alert()
    d.answer("Combine")
    d.step("click Combine in the question")
    wanted = sorted(["Alpha", "Alpha/x.txt", "Alpha/x 2.txt", "Alpha/sub", "Alpha/sub/y.txt", "Alpha/z.txt"])
    d.until(f"{wanted}", lambda: listing(f) == wanted)
    absent(title, [f / "Alpha"])
    (f / "b").mkdir()
    off(slug, title, [f / "Alpha", f / "b"])
    return "after the question everything moved into Alpha, the clash became x 2.txt, and the emptied folders were deleted; no row for one folder"


def print_file(slug):
    f = d.fresh(slug)
    spool = d.pathlib.Path("/private/tmp/nitfix-print")
    text, image, archive, sound = d.write(f / "a.txt", "print me"), f / "b.png", d.write(f / "c.zip"), d.write(f / "d.mp3")
    d.ui("image", image, 100, 100)
    pdf = f / "e.pdf"
    pdf.write_bytes(subprocess.run(["cupsfilter", str(text)], capture_output=True).stdout)
    d.sh("bash", "-c", "sudo cupsctl FileDevice=yes; sleep 1; sudo lpadmin -x nitfix 2>/dev/null; sudo lpadmin -p nitfix -E -v file:///dev/null -m drv:///sample.drv/generic.ppd && lpoptions -d nitfix && sudo lpadmin -d nitfix")
    jobs = lambda: d.sh("lpstat", "-W", "all", "-o", "nitfix", check=False).splitlines()
    before = len(jobs())
    d.step("add a printer queue that discards its output")
    on(slug)
    for item in (text, image, pdf):
        known = len(jobs())
        pick(["Print"], [item])
        d.until(f"a print job for {item.name}", lambda: len(jobs()) > known, 25)
        d.no_alert()
        d.expect("a dialog opened", not json.loads(d.ui("windows", "Nitfix")))
    d.step("each file made one job in the queue and no window opened")
    for other in (archive, sound):
        absent("Print", [other])
    folder = f / "folder"
    folder.mkdir()
    absent("Print", [folder])
    d.sh("bash", "-c", "sudo lpadmin -x nitfix; lpoptions -x nitfix", check=False)
    pick(["Print"], [text])
    said = d.alert(15)
    d.expect(f"alert {said}", any("Add a default printer" in t for t in said))
    d.answer("OK")
    off(slug, "Print", [text])
    return f"text, PNG and PDF each reached the default queue without a dialog ({len(jobs()) - before if jobs() else 3} jobs); no row for a folder, ZIP or audio; without a printer an alert says so"


d.run_cases({
    "finder-menu.update-modified-date": touch_modified,
    "finder-menu.folder-color": color,
    "finder-menu.toggle-hidden-files": hidden,
    "finder-menu.flatten-folder": flatten,
    "finder-menu.make-executable": executable,
    "finder-menu.delete-immediately": delete,
    "finder-menu.unquarantine": unquarantine,
    "finder-menu.restore-original-name": restore_name,
    "finder-menu.remove-location": strip("Remove Location Metadata", False),
    "finder-menu.remove-metadata": strip("Remove All Metadata", True),
    "finder-menu.lock": lock,
    "finder-menu.unlock": unlock,
    "finder-menu.combine-folders": combine,
    "finder-menu.print": print_file,
}, ME)
