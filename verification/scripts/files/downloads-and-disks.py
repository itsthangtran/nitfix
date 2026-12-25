"""Downloads watchers, disks, the Trash and the system Share menu."""
import json, pathlib, shutil, subprocess, time

import drive as d

ME = "files/downloads-and-disks.py"
DOWNLOADS = pathlib.Path.home() / "Downloads"


def clean(*names):
    for name in names:
        item = DOWNLOADS / name
        shutil.rmtree(item, ignore_errors=True) if item.is_dir() else item.unlink(missing_ok=True)


def names():
    return [p.name for p in DOWNLOADS.iterdir()]


def on(slug, options=None):
    d.enable(slug, options)
    d.step(f"turn on {slug}" + (f" with {options}" if options else ""))


def lowercase(slug):
    clean("PHOTO.jpg", "PHOTO.JPG", "Later.HEIC", "Later.heic", "Off.JPG", "Off.jpg", "Half.PDF.crdownload")
    d.write(DOWNLOADS / "PHOTO.JPG", "old")
    on(slug)
    d.until("the file that was already there", lambda: "PHOTO.jpg" in names(), 15)
    d.write(DOWNLOADS / "Half.PDF.crdownload", "part")
    d.write(DOWNLOADS / "Later.HEIC", "new")
    d.until("a new download", lambda: "Later.heic" in names(), 15)
    d.same("contents", (DOWNLOADS / "Later.heic").read_text(), "new")
    d.expect("the unfinished download kept its name", "Half.PDF.crdownload" in names())
    d.step("PHOTO.JPG was there before, Later.HEIC arrives now; read the names in Downloads")
    d.ctl("disable", slug)
    d.write(DOWNLOADS / "Off.JPG", "x")
    time.sleep(6)
    d.expect("Off.JPG keeps its name", "Off.JPG" in names())
    d.step("turn it off: Off.JPG keeps its name")
    clean("PHOTO.jpg", "Later.heic", "Off.JPG", "Half.PDF.crdownload")
    return "PHOTO.JPG and a newly arrived Later.HEIC got lowercase extensions; an unfinished download was left alone"


def archive(slug):
    f = d.fresh(slug)
    clean("old.pdf", "tagged.pdf", "new.pdf")
    for name in ("old.pdf", "tagged.pdf"):
        d.write(DOWNLOADS / name, name)
    tag = '<?xml version="1.0"?><!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd"><plist version="1.0"><array><string>Nitfix Ignore</string></array></plist>'
    d.sh("xattr", "-w", "com.apple.metadata:_kMDItemUserTags", tag, DOWNLOADS / "tagged.pdf")
    offset = 40 * 86_400
    d.sh("sudo", "systemsetup", "-setusingnetworktime", "off", check=False)
    d.sh("sudo", "date", "-r", str(int(time.time()) + offset), check=False)
    now = int(time.time())
    set_clock = lambda at: d.sh("sudo", "date", time.strftime("%m%d%H%M%Y.%S", time.localtime(at)))
    try:
        set_clock(now + offset)
        d.write(DOWNLOADS / "new.pdf", "new")
        d.step("put old.pdf and tagged.pdf (tag Nitfix Ignore) in Downloads, move the clock 40 days on, then add new.pdf")
        on(slug, {"folder": str(f / "Archive")})
        d.until("the archive", lambda: (f / "Archive/old.pdf").exists(), 20)
        time.sleep(1)
        d.expect("old.pdf left Downloads", "old.pdf" not in names())
        d.expect("the tagged and the new file stayed", {"tagged.pdf", "new.pdf"} <= set(names()))
        d.same("contents", (f / "Archive/old.pdf").read_text(), "old.pdf")
        d.step("wait for the first check and list both folders")
        d.ctl("disable", slug)
        d.write(DOWNLOADS / "old.pdf", "again")
        set_clock(now + 2 * offset)
        time.sleep(8)
        d.expect("old.pdf stays with the feature off", "old.pdf" in names())
        d.step("turn it off, move the clock 40 days on again: nothing moves")
    finally:
        set_clock(now + int(time.time() - now) % offset)
        d.sh("sudo", "systemsetup", "-setusingnetworktime", "on", check=False)
        clean("old.pdf", "tagged.pdf", "new.pdf")
    return "after 40 days old.pdf moved to the archive folder; the tagged file and a new one stayed"


ICS = "\r\n".join([
    "BEGIN:VCALENDAR", "VERSION:2.0", "PRODID:-//nitfix//check//EN", "BEGIN:VEVENT", "UID:%s", "DTSTAMP:20270101T000000Z",
    "DTSTART:20270105T100000Z", "DTEND:20270105T110000Z", "SUMMARY:Nitfix check", "BEGIN:VALARM", "ACTION:DISPLAY",
    "DESCRIPTION:Reminder", "TRIGGER:-PT15M", "END:VALARM", "END:VEVENT", "END:VCALENDAR", ""])


def calendar(slug):
    clean("event.ics", "second.ics", "off.ics", "before.ics")
    trash = lambda name: d.script('tell application "Finder" to return (count of (items of trash whose name starts with "%s"))' % name)
    handled = lambda: d.sh("bash", "-c", "ls \"$TMPDIR\"nitfix-calendar/*/*.ics 2>/dev/null", check=False).split()
    d.sh("bash", "-c", "rm -rf \"$TMPDIR\"nitfix-calendar", check=False)
    d.write(DOWNLOADS / "before.ics", ICS % "before")
    on(slug)
    d.write(DOWNLOADS / "event.ics", ICS % "one")
    d.until("the download to go", lambda: "event.ics" not in names(), 20)
    d.until("Calendar", lambda: subprocess.run(["pgrep", "-x", "Calendar"], capture_output=True).returncode == 0, 20)
    time.sleep(4)
    d.shot("calendar-import")
    d.expect("it is in the Trash", trash("event") != "0")
    d.expect("an older file stayed", "before.ics" in names())
    first = [p for p in handled() if p.endswith("event.ics")]
    d.expect("the copy kept its alarm", first and "VALARM" in pathlib.Path(first[0]).read_text())
    d.step("save event.ics in Downloads: Calendar opens with it and the download is in the Trash")
    d.ctl("set", slug, '{"remove-alarms":true}')
    d.write(DOWNLOADS / "second.ics", ICS % "two")
    d.until("the second download to go", lambda: "second.ics" not in names(), 20)
    second = d.until("the second copy", lambda: [p for p in handled() if p.endswith("second.ics")])
    text = pathlib.Path(second[0]).read_text()
    d.expect("no alarm, event kept", "VALARM" not in text and "SUMMARY:Nitfix check" in text)
    d.step("turn on Remove alarms: the calendar file Calendar gets has the event and no alarm")
    d.ctl("disable", slug)
    d.write(DOWNLOADS / "off.ics", ICS % "three")
    time.sleep(6)
    d.expect("off.ics stays", "off.ics" in names())
    d.step("turn it off: off.ics stays in Downloads")
    d.ctl("set", slug, "{}")
    subprocess.run(["killall", "Calendar"], capture_output=True)
    clean("off.ics", "before.ics")
    return "event.ics opened in Calendar and went to the Trash; with the option the event had no alarm; an older file was left alone"


def eject(slug):
    f = d.fresh(slug)
    disks = {name: pathlib.Path("/Volumes") / name for name in ("NitfixOne", "NitfixTwo")}
    for name in disks:
        d.sh("hdiutil", "create", "-size", "5m", "-fs", "HFS+", "-volname", name, f / f"{name}.dmg")
    attach = lambda: [d.sh("hdiutil", "attach", f / f"{name}.dmg") for name in disks if not disks[name].exists()]
    attach()
    on(slug)
    d.ui("tray", "Nitfix", "Eject all disks")
    d.until("both disks to go", lambda: not any(p.exists() for p in disks.values()), 20)
    d.step("attach two disk images, click Eject all disks in the menu bar menu: both are gone")
    attach()
    d.ctl("set", slug, json.dumps({"excluded": ["/Volumes/NitfixTwo"]}))
    d.ui("tray", "Nitfix", "Eject all disks")
    d.until("the first disk to go", lambda: not disks["NitfixOne"].exists(), 20)
    time.sleep(1)
    d.expect("the excluded disk stays", disks["NitfixTwo"].exists())
    d.step("exclude NitfixTwo and click again: only NitfixOne is gone")
    d.ctl("disable", slug)
    d.expect("no row in the menu", "Eject all disks" not in d.titles(json.loads(d.ui("tray", "Nitfix"))))
    d.step("turn it off: the row is gone and the disk stays")
    d.sh("hdiutil", "detach", disks["NitfixTwo"], "-force", check=False)
    d.ctl("set", slug, "{}")
    return "two mounted disk images were ejected; an excluded one stayed mounted"


def trash(slug):
    f = d.fresh(slug)
    count = lambda: int(d.script('tell application "Finder" to return count of items of trash'))

    def fill():
        a = d.write(f / f"gone-{time.time()}.txt")
        d.script('on run argv\ntell application "Finder" to delete (POSIX file (item 1 of argv) as alias)\nend run', str(a))
        d.until("something in the Trash", lambda: count() > 0)

    fill()
    on(slug)
    d.ui("tray", "Nitfix", "Empty the Trash")
    d.until("an empty Trash", lambda: count() == 0, 30)
    d.step("put a file in the Trash and click Empty the Trash in the menu bar menu: it is empty, without a question")
    fill()
    d.ctl("set", slug, '{"confirm":true}')
    d.ui("tray", "Nitfix", "Empty the Trash")
    text = d.alert()
    d.expect(f"alert {text}", "Empty the Trash?" in text)
    d.shot("empty-trash")
    d.answer("Cancel")
    d.expect("Cancel keeps the item", count() > 0)
    d.ui("tray", "Nitfix", "Empty the Trash")
    d.alert()
    d.answer("Empty Trash")
    d.until("an empty Trash", lambda: count() == 0, 30)
    d.step("turn on Ask before emptying: Cancel keeps the item, Empty Trash deletes it")
    d.ctl("disable", slug)
    d.expect("no row in the menu", "Empty the Trash" not in d.titles(json.loads(d.ui("tray", "Nitfix"))))
    d.step("turn it off: the row is gone")
    d.ctl("set", slug, "{}")
    return "the Trash emptied at once, and with the option only after confirming"


def share_menu(slug):
    ids = {"mail": "com.apple.share.Mail.compose", "messages": "com.apple.share.Messages.window", "airdrop": "com.apple.share.AirDrop.send"}
    election = lambda: {key: d.sh("pluginkit", "-m", "-A", "-i", id, check=False)[:1] for key, id in ids.items()}
    before = election()
    d.step(f"read the share extensions with pluginkit: {before}")
    on(slug, {"mail": True, "messages": True})
    d.until("both off", lambda: (now := election())["mail"] == "-" and now["messages"] == "-" and now["airdrop"] == before["airdrop"])
    d.step("check Remove Mail and Remove Messages: pluginkit reports both off and AirDrop unchanged")
    d.ctl("set", slug, '{"mail":true}')
    d.until("Messages back", lambda: election() == before | {"mail": "-"})
    d.step("uncheck Remove Messages: only Mail stays off")
    d.ctl("disable", slug)
    d.until("everything back", lambda: election() == before)
    d.step("turn it off: every extension is as before")
    d.ctl("set", slug, "{}")
    return "Mail and Messages went off and came back; turning the feature off restored the earlier state"


d.run_cases({
    "lowercase-extensions": lowercase,
    "eject-all-disks": eject,
    "empty-trash": trash,
    "open-ics-downloads": calendar,
    "share-menu-exclude": share_menu,
    "archive-downloads": archive,
}, ME)
