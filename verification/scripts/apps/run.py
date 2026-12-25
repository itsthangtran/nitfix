"""Apps group: guest.sh apps/run.py [slug...]"""
from desk import *

NITFIX = "io.github.itsthangtran.nitfix"
DOWNLOADS, TRASH = HOME / "Downloads", HOME / ".Trash"


def menu_action(title):
    ui("tray", NITFIX, title)


def texts(process=NITFIX):
    done = subprocess.run([UI, "texts", process], capture_output=True, text=True)
    return done.stdout if done.returncode == 0 else ""


def dialog(part, seconds=10):
    return until(f"a dialog with “{part}”", lambda: part in texts() and texts(), seconds)


def press(button):
    time.sleep(0.8)  # The dialog grows while it opens.
    ui("press", NITFIX, button, "AXButton")


def quit_all(slug):
    docs(1); calculator(); sh("open", HOME); in_front(FINDER)
    enable(slug, {"excluded-apps": [CALC]}); hotkey(slug)
    until("TextEdit quits", lambda: not runs(TEXT)); until("Finder's window closes", lambda: not ax(FINDER))
    stays("the excluded Calculator stays", lambda: runs(CALC)); expect("Finder and Nitfix stay", runs(FINDER) and runs(NITFIX))
    ctl("set", slug, "{}"); docs(1); keys("cmd+", N, "cmd-"); time.sleep(0.8); ui("type", "unsaved"); time.sleep(0.6); chord(); step("press it with unsaved text")
    until("Calculator quits too", lambda: not runs(CALC)); stays("unsaved text keeps TextEdit", lambda: runs(TEXT))
    stop(TEXT); docs(1); hotkey_off(slug); chord(); stays("once off, nothing quits", lambda: runs(TEXT))
    return "TextEdit quit, Finder's window closed and the excluded Calculator stayed; an unsaved document kept TextEdit open"


def quit_others(slug):
    calculator(); sh("open", HOME); in_front(FINDER); docs(1); hotkey(slug)
    until("Calculator quits", lambda: not runs(CALC)); stays("TextEdit stays in front", lambda: front() == TEXT)
    expect("Finder's window stays", ax(FINDER))
    hotkey_off(slug); calculator(); docs(1); chord(); stays("once off, nothing quits", lambda: runs(CALC))
    return "Calculator quit while TextEdit stayed in front and Finder kept its window"


def guard_q(slug):
    docs(1); keys("cmd+", Q, "cmd-"); until("before, Command+Q quits", lambda: not runs(TEXT))
    docs(1); enable(slug); keys("cmd+", Q, "cmd-"); step("press Command+Q once"); stays("once is ignored", lambda: runs(TEXT))
    keys("cmd+", Q, "wait120", Q, "cmd-"); step("press Q twice while holding Command"); until("twice quits", lambda: not runs(TEXT))
    docs(1); keys("cmd+", "shift+", Q, "shift-", "cmd-"); step("press Shift+Command+Q"); until("Shift quits", lambda: not runs(TEXT))
    docs(1); layers = len(read("layers")); keys("cmd+", f"{Q}+", "wait400"); step("hold Command+Q")
    expect("the timer shows", len(read("layers")) > layers); shot(slug)
    time.sleep(1); keys(f"{Q}-", "cmd-"); until("the hold quits", lambda: not runs(TEXT))
    enable(slug, {"scope": "exclude", "apps": [TEXT]}); docs(1); keys("cmd+", Q, "cmd-"); step("exclude TextEdit"); until("an excluded app quits at once", lambda: not runs(TEXT))
    ctl("set", slug, "{}"); off(slug); docs(1); keys("cmd+", Q, "cmd-"); until("once off, it quits at once", lambda: not runs(TEXT))
    return "One Command+Q was ignored; twice, with Shift, or held with a timer it quit. An excluded app and once off quit at once"


def terminal(slug):
    TERM = "com.apple.Terminal"; stop(TERM); docs(1); hotkey(slug)
    in_front(TERM, 15); until("a window", lambda: ax(TERM)); time.sleep(1.5); shot(slug)
    chord(); step("press it again"); until("Terminal hides", lambda: hidden(TERM)); in_front(TEXT)
    chord(); step("and again"); in_front(TERM); expect("a window", ax(TERM)); time.sleep(0.5)
    script('tell application "Terminal" to close every window'); time.sleep(1); activate(TEXT); chord(); step("close its window, press it")
    in_front(TERM); until("a new window", lambda: ax(TERM), 5)
    activate(TEXT); hotkey_off(slug); chord(); stays("once off, nothing", lambda: front() == TEXT); stop(TERM)
    return "The hotkey opened Terminal with a window, hid it and returned to TextEdit, and made a new window when there was none"


def launch(slug):
    stop(CALC); docs(1)
    enable(slug, {"app-1": CALC, "shortcut-1": {"key": K, "mods": {"command": True, "control": True, "option": True}}})
    chord(); step("give Calculator a shortcut and press it"); in_front(CALC, 10); until("its window", lambda: opened(CALC)); time.sleep(1)
    chord(); step("press it again"); until("it hides", lambda: hidden(CALC)); in_front(TEXT); time.sleep(0.5)
    chord(); in_front(CALC); activate(TEXT); step("focus TextEdit, press it"); chord(); in_front(CALC); activate(TEXT)
    off(slug); chord(); stays("once off, nothing", lambda: front() == TEXT)
    return "The shortcut opened Calculator, hid it and returned to TextEdit, and focused it again; once off it did nothing"


def auto(slug):
    docs(1); calculator(); activate(TEXT)
    enable(slug, {"app-1": CALC, "minutes-1": 1, "app-2": TEXT, "action-2": "hide", "minutes-2": 1, "ignore-media-2": True})
    film = HOME / "v/film.mov"; film.unlink(missing_ok=True)
    recorder = subprocess.Popen(["screencapture", "-v", "-V", "85", "-x", str(film)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(2); activate(FINDER); left = time.time(); since = lambda: time.time() - left
    step("rules for one minute: quit Calculator, and hide TextEdit even while recording; record the screen for 82 s and leave both apps")
    time.sleep(45); expect("both still there after 45 s", runs(CALC) and not hidden(TEXT))
    until("TextEdit hides", lambda: hidden(TEXT), 30); hid = since()
    expect("the recording still runs", recorder.poll() is None)
    time.sleep(max(0, 82 - since())); expect("Calculator waits for the recording", runs(CALC) and recorder.poll() is None)
    subprocess.run(["pkill", "-INT", "-x", "screencapture"]); time.sleep(3); recorder.kill(); recorder.wait(); ended = since(); until("Calculator quits", lambda: not runs(CALC), 35); quit_after = since()
    expect("TextEdit still runs", runs(TEXT)); film.unlink(missing_ok=True)
    calculator(); activate(FINDER); off(slug); step("open Calculator again, leave it and turn the feature off")
    stays("once off, it keeps running", lambda: runs(CALC), 70)
    return f"TextEdit hid {hid:.0f} s after leaving it. Calculator waited for the screen recording, which ended after {ended:.0f} s, and quit after {quit_after:.0f} s. Once off it kept running for 70 s. The pauses for the camera and the microphone need hardware and are on docs/hardware-session.md"


def export(slug):
    sh("defaults", "write", TEXT, "NitfixProbe", "-string", "one")
    for old in DOWNLOADS.glob("*.app-settings"): old.unlink()
    enable(slug, {"apps": [TEXT, "com.apple.dock"]}); hotkey(slug)
    files = until("two files", lambda: len(found := sorted(DOWNLOADS.glob("*.app-settings"))) == 2 and found)
    data = plistlib.loads((DOWNLOADS / "TextEdit.app-settings").read_bytes()); same("a setting", data["NitfixProbe"], "one")
    expect("a property list as text", (DOWNLOADS / "TextEdit.app-settings").read_bytes().startswith(b"<?xml"))
    chord(); step("press it again"); until("the first file is kept", lambda: (DOWNLOADS / "TextEdit 2.app-settings").exists())
    ctl("set", slug, "{}"); time.sleep(0.3); chord(); step("without chosen apps, press it and click Export All")
    dialog("Export the settings of which apps?"); shot(slug); press("Export All")
    folder = until("a dated folder", lambda: list(DOWNLOADS.glob("App settings *")), 20)[0]
    until("many files", lambda: len(list(folder.glob("*.app-settings"))) > 5, 30); count = len(list(folder.glob("*")))
    hotkey_off(slug); chord(); time.sleep(1); expect("once off, no dialog", "which apps" not in texts())
    return f"TextEdit's and the Dock's settings became {[one.name for one in files]}, a second run made a numbered file, and Export All made {count} files in {folder.name}"


def import_(slug):
    if not (DOWNLOADS / "TextEdit.app-settings").exists():
        sh("defaults", "write", TEXT, "NitfixProbe", "-string", "one")
        ctl("run", "export-app-settings", "--args", json.dumps({"apps": [TEXT]}))
    file = until("an export", lambda: next(iter(DOWNLOADS.glob("TextEdit*.app-settings")), None))
    sh("defaults", "write", TEXT, "NitfixProbe", "-string", "two"); sh("defaults", "write", TEXT, "NitfixExtra", "-int", "1")
    value = lambda key: sh("defaults", "read", TEXT, key, check=False)
    docs(1); ctl("enable", slug)
    sh("open", file); step("open TextEdit.app-settings from Finder"); dialog("Replace the settings of TextEdit?"); shot(slug)
    press("Cancel"); step("click Cancel"); time.sleep(1); same("cancelling changes nothing", value("NitfixProbe"), "two")
    pid = app(TEXT)["pid"]; sh("open", file); dialog("Replace the settings of TextEdit?"); press("Replace"); step("open it again and click Replace")
    until("the settings are replaced", lambda: value("NitfixProbe") == "one"); same("extra settings are gone", value("NitfixExtra"), "")
    until("TextEdit reopens", lambda: runs(TEXT) and app(TEXT)["pid"] != pid, 15)
    backup = until("a backup in the Trash", lambda: next(iter(TRASH.glob("TextEdit before import*")), None))
    same("the backup", plistlib.loads(backup.read_bytes())["NitfixProbe"], "two")
    sh("defaults", "delete", TEXT, "NitfixProbe", check=False); ctl("disable", slug)
    return f"Opening the file asked first; Replace restored the exported settings, reopened TextEdit and left {backup.name} in the Trash"


def image(name, make):
    """A disk image of a folder that `make` fills."""
    folder = fresh(name); make(folder); dmg = HOME / f"v/{name}.dmg"
    sh("hdiutil", "create", "-ov", "-volname", name, "-srcfolder", folder, "-format", "UDZO", dmg)
    return dmg


def unmount(name):
    sh("hdiutil", "detach", "-force", f"/Volumes/{name}", check=False)


def dmg(slug):
    app_path = pathlib.Path("/Applications/Sample.app"); version = lambda: plistlib.loads((app_path / "Contents/Info.plist").read_bytes())["CFBundleShortVersionString"]
    shutil.rmtree(app_path, ignore_errors=True)
    one, two = image("Sample", lambda folder: sample(folder, "1")), None
    enable(slug, {"open-app": False}); sh("open", one); step("open a disk image with Sample.app"); dialog("Install Sample?", 25); shot(slug)
    press("Not Now"); step("click Not Now"); time.sleep(1); expect("nothing is copied", not app_path.exists()); expect("the volume stays", pathlib.Path("/Volumes/Sample").exists())
    unmount("Sample"); time.sleep(1); sh("open", one); dialog("Install Sample?", 25); press("Install"); step("open it again and click Install")
    until("the app is installed", app_path.exists, 20); until("the image is ejected", lambda: not pathlib.Path("/Volumes/Sample").exists(), 20); same("version", version(), "1")
    expect("the image stays", one.exists())
    shutil.rmtree(HOME / "Documents/verify/Sample"); two = image("Sample", lambda folder: sample(folder, "2"))
    ctl("set", slug, json.dumps({"open-app": False, "trash-image": True})); sh("open", two); dialog("goes to the Trash", 25); press("Install"); step("trash-image: install version 2 over it")
    until("version 2", lambda: app_path.exists() and version() == "2", 20); until("the image goes to the Trash", lambda: not two.exists(), 20)
    expect("the old version is in the Trash", list(TRASH.glob("Sample*.app")))
    off(slug); three = image("Sample", lambda folder: sample(folder, "3")); sh("open", three)
    until("mounted", pathlib.Path("/Volumes/Sample").exists, 25); time.sleep(2); expect("once off, no question", "Install Sample?" not in texts()); unmount("Sample")
    shutil.rmtree(app_path)
    ctl("set", slug, "{}"); ctl("enable", slug); step("default options: install again")
    four = image("Sample", lambda folder: sample(folder, "4")); sh("open", four); dialog("Install Sample?", 25); press("Install")
    until("the app opens", lambda: runs("test.sample") and opened("test.sample"), 25); same("it runs from Applications", sh("bash", "-c", "ps -o comm= -p $(pgrep -x Sample)"), str(app_path / "Contents/MacOS/Sample"))
    stop("test.sample"); shutil.rmtree(app_path)
    def package(folder):
        sh("pkgbuild", "--root", sample(HOME / "v/package", "1").parent, "--install-location", "/tmp/never", "--identifier", "test.package", folder / "Setup.pkg")
    shutil.rmtree(HOME / "v/package", ignore_errors=True)
    five = image("Package", package); sh("open", five); step("open a disk image with Setup.pkg"); dialog("Open Setup?", 25); shot(slug + "-package"); press("Open")
    until("Installer shows the package", lambda: runs("com.apple.installer") and "Setup" in ui("texts", "com.apple.installer"), 20)
    expect("nothing is copied or ejected", not app_path.exists() and pathlib.Path("/Volumes/Package").exists()); stop("com.apple.installer"); unmount("Package")
    return "With the default options the installed app opened, and Setup.pkg only opened in Installer. Install copied Sample.app to Applications and ejected the image; version 2 replaced it, with the old one and the image in the Trash; no question once off"


def license(slug):
    raw = image("Licensed", lambda folder: write(folder / "note.txt", "x"))
    # Pre-UDIF license resources, as disk image tools write them.
    text = base64.b64encode(b"You may use this sample.").decode()
    record = lambda data: [{"Attributes": "0x0000", "Data": base64.b64decode(data), "ID": "5000", "Name": "English"}]
    resources = {"LPic": record(base64.b64encode(bytes([0, 0, 0, 1, 0, 0, 0, 0, 0, 0])).decode()), "TEXT": record(text)}
    buttons = b"\x00\x06" + b"".join(bytes([len(one)]) + one.encode() for one in ("English", "Agree", "Disagree", "Print", "Save", "Press Agree to mount."))
    resources["STR#"] = record(base64.b64encode(buttons).decode())
    rez = write(HOME / "v/license.plist", plistlib.dumps(resources))
    done = subprocess.run(["hdiutil", "udifrez", str(raw), "-xml", str(rez)], capture_output=True, text=True)
    expect(f"the license is attached: {done.stderr}", done.returncode == 0)
    volume = pathlib.Path("/Volumes/Licensed")
    sh("open", raw); time.sleep(6); expect("before, it waits for the license", not volume.exists()); shot(slug)
    enable(slug); step("open a disk image with a license, then turn the feature on"); until("it mounts", volume.exists, 15); unmount("Licensed"); time.sleep(1)
    sh("open", raw); step("open it again"); until("it mounts by itself", volume.exists, 20); unmount("Licensed"); time.sleep(1)
    off(slug); sh("open", raw); time.sleep(6); expect("once off, it waits", not volume.exists()); subprocess.run(["killall", "DiskImages UI Agent", "diuiagent"], capture_output=True)
    return "The image mounted without a click on Agree while on, and waited for the license before and once off"


def reset(slug):
    sql = 'select count(*) from access where client="com.apple.calculator"'
    listed = sh("bash", "-c", "sudo lsof -c tccd -Fn 2>/dev/null | sed -n 's/^n//p' | grep 'TCC.db$' | sort -u", check=False).splitlines()
    db = next(path for path in listed if not path.removeprefix("/private").startswith("/Library/"))
    row = "INSERT OR REPLACE INTO access (service, client, client_type, auth_value, auth_reason, auth_version, indirect_object_identifier_type, indirect_object_identifier) VALUES ('%s', 'com.apple.calculator', 0, 2, 4, 1, NULL, 'UNUSED');"
    sh("sudo", "sqlite3", db, ".timeout 20000", row % "kTCCServiceSystemPolicyDocumentsFolder" + row % "kTCCServiceMicrophone")
    count = lambda: int(sh("sudo", "sqlite3", db, sql)); same("two grants", count(), 2)
    calculator(); pid = app(CALC)["pid"]; hotkey(slug); dialog("Choose an app to reset its privacy permissions."); step("choose Calculator in the panel")
    keys("cmd+", "shift+", 5, "shift-", "cmd-"); time.sleep(1); ui("type", "/System/Applications/Calculator.app"); time.sleep(0.8); keys(RETURN); time.sleep(1); keys(RETURN)
    dialog("Reset the privacy permissions of Calculator?"); shot(slug); same("nothing happened yet", count(), 2); press("Reset"); step("click Reset")
    until("the grants are gone", lambda: count() == 0); until("Calculator reopens", lambda: runs(CALC) and app(CALC)["pid"] != pid, 15)
    hotkey_off(slug); chord(); time.sleep(1); expect("once off, no panel", "Choose an app" not in texts())
    return "After choosing Calculator and confirming, its two grants were gone and it reopened"


import base64
run_desk({"quit-all-apps": quit_all, "quit-all-except-front": quit_others, "guard-command-q": guard_q, "toggle-terminal": terminal,
          "app-launch-hotkeys": launch, "auto-quit-apps": auto, "export-app-settings": export, "import-app-settings": import_,
          "dmg-install-offer": dmg, "dmg-accept-license": license, "reset-app-permissions": reset},
         "verification/scripts/apps/run.py", lambda: stop(TEXT, CALC))
