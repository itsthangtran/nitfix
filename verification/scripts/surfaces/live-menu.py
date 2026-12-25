"""The features that live in the menu bar menu, used the way a person uses them: by clicking."""
import json, os, pathlib, subprocess, time

import drive as d

APP = "io.github.itsthangtran.nitfix"


def option_driver():
    """The shared driver picks menu rows without modifiers, so this builds one that can hold Option."""
    source = pathlib.Path(d.__file__).with_name("ui.swift").read_text()
    plain = "Array(words[2...]), [])"
    d.expect("ui.swift changed how it picks tray rows", plain in source)
    held = 'Array(words[2...]), flags(ProcessInfo.processInfo.environment["MODS"] ?? "none"))'
    pathlib.Path("/tmp/ui-mods.swift").write_text(source.replace(plain, held))
    d.sh("swiftc", "-swift-version", "5", "-suppress-warnings", "-o", "/tmp/ui-mods", "/tmp/ui-mods.swift", timeout=120)
    d.UI = "/tmp/ui-mods"


def tray(*path, mods="none", env=()):
    done = subprocess.run([d.UI, "tray", APP, *path], capture_output=True, text=True, env={**os.environ, "MODS": mods, **dict(env)}, timeout=30)
    if done.returncode:
        raise d.Failed(done.stderr + done.stdout)
    return done.stdout


def rows(name):
    """Lists the menu's rows and keeps a picture of it."""
    shown = tray(env={"KEEP": "1"})
    time.sleep(0.4)
    d.shot(name)
    d.ui("key", d.ESCAPE)
    time.sleep(0.3)
    return shown


def keep_awake(slug):
    def session():
        time.sleep(0.6)
        return d.states()[slug]["options"]["session"]

    def held():
        return "nitfix" in d.sh("pmset", "-g", "assertions").lower()

    d.step("turn on keep-awake with its active icon and click its row in the menu")
    d.enable(slug, {"active-icon": True})
    d.expect("something of Nitfix held the Mac awake before", not held())
    tray("Keep the Mac awake")
    first = session()
    d.expect("macOS lists no hold by Nitfix", held())
    d.expect("the row does not name the mode", "display stays on" in rows("keep-awake"))
    d.step("click it again")
    tray("Keep the Mac awake (display stays on)")
    d.same("session after the second click", session(), None)
    d.expect("macOS still lists a hold by Nitfix", not held())
    d.step("click it while holding Option, then once more to end it")
    tray("Keep the Mac awake", mods="alt")
    second = session()
    d.expect(f"Option did not use the other display choice: {first} {second}", first["display"] and not second["display"])
    d.expect("the row does not name the mode", "display may sleep" in rows("keep-awake-option"))
    tray("Keep the Mac awake (display may sleep)")
    d.same("session at the end", session(), None)
    return "the menu named the mode, macOS listed the hold only while it was on, and with Option the mode was 'display may sleep'"


TEST_BROWSER = "io.github.itsthangtran.nitfix.test-browser"
def install_browser():
    """A second app that says it opens web pages, since a new Mac only has Safari."""
    app = pathlib.Path("/Applications/Test Browser.app/Contents")
    (app / "MacOS").mkdir(parents=True, exist_ok=True)
    schemes = "".join(f"<dict><key>CFBundleURLName</key><string>web</string><key>CFBundleURLSchemes</key><array><string>{s}</string></array></dict>" for s in ("http", "https"))
    (app / "Info.plist").write_text(f"""<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>{TEST_BROWSER}</string><key>CFBundleName</key><string>Test Browser</string>
<key>CFBundleExecutable</key><string>test</string><key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleURLTypes</key><array>{schemes}</array>
<key>CFBundleDocumentTypes</key><array><dict><key>CFBundleTypeRole</key><string>Viewer</string><key>LSItemContentTypes</key><array><string>public.html</string><string>public.xhtml</string></array></dict></array>
</dict></plist>""")
    source = pathlib.Path("/tmp/test-browser.swift")
    source.write_text("import AppKit\nlet app = NSApplication.shared\napp.setActivationPolicy(.regular)\napp.run()\n")
    d.sh("swiftc", "-swift-version", "5", "-o", str(app / "MacOS/test"), str(source), timeout=120)
    d.sh("codesign", "--force", "--sign", "-", str(app.parent))
    d.sh("/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister", "-f", str(app.parent))
    heard = pathlib.Path("/tmp/heard.swift")
    heard.write_text("import Foundation\nlet name = Notification.Name(\"io.github.itsthangtran.nitfix.defaultBrowserDidChange\")\nDistributedNotificationCenter.default().addObserver(forName: name, object: nil, queue: nil) { _ in print(\"changed\"); fflush(stdout) }\nRunLoop.main.run()\n")
    d.sh("swiftc", "-swift-version", "5", "-o", "/tmp/heard", str(heard), timeout=120)


def default_browser(slug):
    install_browser()

    def now():
        return d.ctl("run", slug).strip()

    def heard():
        return pathlib.Path("/tmp/heard.txt").read_text().count("changed")

    d.enable(slug, {"show-browsers": False})
    listener = subprocess.Popen(["/tmp/heard"], stdout=open("/tmp/heard.txt", "w"))
    time.sleep(1)
    try:
        d.same("the browser at first", now(), "com.apple.Safari")
        d.until("both browsers", lambda: "Test Browser" in d.ctl("run", slug, "--args", '{"list":true}'))
        d.step("choose a second browser in the Default browser submenu")
        tray("Default browser", "Test Browser")
        d.until("the new default", lambda: now() == TEST_BROWSER, 15)
        d.until("the notification", lambda: heard() == 1)
        d.shot("default-browser")
        d.step("list the browsers in the menu itself and Option-click the other one")
        d.expect("the wrong browser opened", d.ui("front") != TEST_BROWSER)
        d.ctl("set", slug, '{"show-browsers": true}')
        tray("Test Browser", mods="alt")
        d.until("the other browser in front", lambda: d.ui("front") == TEST_BROWSER)
        d.same("the default after Option-click", now(), TEST_BROWSER)
        d.step("click Safari")
        tray("Safari")
        d.until("Safari as the default again", lambda: now() == "com.apple.Safari", 15)
        d.until("the second notification", lambda: heard() == 2)
    finally:
        listener.kill()
        subprocess.run(["pkill", "-f", "Test Browser.app"])
    return "both clicks changed the default without a question left to answer, each posted one notification, and Option-click only opened the browser"


def shortcuts(slug):
    import sqlite3
    make = {"nf-dark": [{"action": "is.workflow.actions.appearance", "args": {"operation": "set", "style": "dark"}, "returns": False}]}

    def dark():
        return d.script('tell application "System Events" to tell appearance preferences to get dark mode').strip() == "true"

    def light():
        d.script('tell application "System Events" to tell appearance preferences to set dark mode to false')
        d.until("light mode", lambda: not dark())

    pathlib.Path("/tmp/spec.json").write_text(json.dumps(make))
    d.sh("open", "-g", "-a", "Shortcuts")
    time.sleep(4)
    for name in ("Shortcuts", "siriactionsd", "BackgroundShortcutRunner"):
        d.sh("killall", "-9", name, check=False)
    time.sleep(1)
    d.sh("python3", str(pathlib.Path(__file__).parents[1] / "shortcuts/make.py"), "/tmp/spec.json")
    d.sh("killall", "siriactionsd", check=False)
    time.sleep(2)
    # Shortcuts made this way run by identifier only, so that stands in for the name.
    with sqlite3.connect(str(d.HOME / "Library/Shortcuts/Shortcuts.sqlite"), timeout=20) as db:
        name = db.execute("SELECT ZWORKFLOWID FROM ZSHORTCUT WHERE ZNAME = 'nf-dark'").fetchone()[0]
    # Setting options replaces all of them, so every call names the shortcut.
    d.enable(slug, {"shortcuts": name})
    for submenu, path in ((False, [name]), (True, ["Run a shortcut", name])):
        d.step("click a favorite shortcut that turns on dark mode, " + ("in the submenu" if submenu else "in the menu"))
        d.ctl("set", slug, json.dumps({"shortcuts": name, "submenu": submenu}))
        light()
        tray(*path)
        d.until("dark mode, which the shortcut turns on", dark, 45)
    light()
    d.step("show favorites only in TextEdit, and open the menu with and without it in front")
    d.ctl("set", slug, json.dumps({"shortcuts": name, "apps": ["com.apple.TextEdit"]}))
    d.expect("shown outside TextEdit", name not in rows("run-shortcuts-hidden"))
    d.sh("open", "-a", "TextEdit")
    d.until("TextEdit in front", lambda: d.ui("front") == "com.apple.TextEdit")
    time.sleep(1)
    d.expect("missing in TextEdit", name in rows("run-shortcuts-textedit"))
    d.sh("pkill", "-x", "TextEdit", check=False)
    return "the shortcut ran from the menu and from the submenu, and its row was there only with TextEdit in front"


def inspector(slug):
    d.enable(slug)
    d.step("click the inspector's row in the menu, press Detect, then Command+Space")
    tray("Inspect who owns a shortcut…")
    d.until("the page", lambda: "inspector-detect" in d.ui("dump", APP))
    d.ui("press", APP, "inspector-detect")
    time.sleep(3)
    d.ui("key", 49, "cmd")
    time.sleep(1.5)
    d.ui("key", d.ESCAPE)
    d.until("a finding", lambda: "Results for" in d.ui("texts", APP))
    d.shot("shortcut-inspector")
    d.expect("Spotlight is not named", "Show Spotlight search" in d.ui("texts", APP))
    d.step("press Stop, right-click an app and choose Copy path, then Show in Finder")
    d.ui("press", APP, "inspector-detect")
    time.sleep(0.8)
    d.same("state", d.ctl("run", slug, "--args", '{"state":"get"}').strip(), "off")
    line = next(line for line in d.ui("dump", APP).splitlines() if 'identifier="app-' in line)
    x, y, _, height = d.rect(line)

    def pick(downs):
        d.ui("right", x + 60, y + height // 2)
        time.sleep(0.8)
        for _ in range(downs):
            d.ui("key", 125)
        d.ui("key", 36)
        time.sleep(0.8)

    d.set_clipboard("before")
    pick(2)
    path = d.clipboard()
    # Never printed: this text did not come from the script.
    d.expect("no path was copied", path.startswith("/") and os.path.exists(path))
    pick(1)
    d.until("Finder in front", lambda: d.ui("front") == "com.apple.finder")
    d.until("the app selected in Finder", lambda: [str(one).rstrip("/") for one in d.selection()] == [path.rstrip("/")])
    return "it named Spotlight for Command+Space, and the right-click menu copied an app's path and showed the app in Finder"


option_driver()
d.run_cases({
    "keep-awake": keep_awake,
    "default-browser": default_browser,
    "run-shortcuts-menu": shortcuts,
    "shortcut-inspector": inspector,
}, "surfaces/live-menu.py")
