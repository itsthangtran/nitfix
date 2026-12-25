"""Drives the toggles, apple-apps and system groups with real hotkeys. Arguments limit it to those slugs."""
import ctypes, os, re, sys, time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../system"))
from guest import *

HOTKEY = ("k", "cmd", "ctrl", "opt", "shift")


class Hotkey:
    """Gives an action a hotkey for a while. Pressing it is how a person runs the action."""
    def __init__(self, case): self.case = case

    def __enter__(self):
        said = ctl("hotkey", self.case.slug, "cmd+ctrl+opt+shift+k")
        self.case.step(f"set the hotkey of {self.case.slug} to Control-Option-Shift-Command-K {said}".strip())
        time.sleep(0.4)
        return self

    def press(self, pause=1.0):
        key(*HOTKEY)
        self.case.step("press the hotkey")
        time.sleep(pause)

    def __exit__(self, *_):
        ctl("hotkey", self.case.slug, "none")
        ctl("disable", self.case.slug)


def flips(slug, read, picture=False, pause=1.0):
    """Presses the hotkey twice. `read` asks macOS, not Nitfix, and Nitfix has to agree."""
    if not wanted(slug): return
    with Case(slug) as case, Hotkey(case) as hotkey:
        first = read()
        case.equal("Nitfix agrees with macOS before", state(slug), "on" if first else "off")
        hotkey.press(pause)
        case.check(f"macOS changed from {first} to {not first}", until(lambda: read() != first, 6), read())
        case.equal("Nitfix agrees", state(slug), "off" if first else "on")
        if picture: case.shot("changed")
        hotkey.press(pause)
        case.check(f"a second press restores {first}", until(lambda: read() == first, 6), read())
        if picture: case.shot("restored")


def flag(domain, name): return default(domain, name) in ("1", "true", "YES")


MANAGER = "com.apple.WindowManager"


def desktop(slug):
    """Something to see on an otherwise covered desktop."""
    if not wanted(slug): return
    path = os.path.expanduser("~/Desktop/Nitfix probe.txt")
    with open(path, "w") as file: file.write("x")
    osa('tell application "System Events" to set visible of (every process whose visible is true and name is not "Finder") to false')
    osa('tell application "Finder" to close every Finder window')
    time.sleep(1.5)


for slug in ("desktop-icons-toggle", "desktop-widgets-toggle", "desktop-icons-widgets-toggle"): desktop(slug)
flips("dark-mode-toggle", lambda: osa('tell application "System Events" to get dark mode of appearance preferences') == "true", True, 2)
flips("menu-bar-autohide-toggle", lambda: osa('tell application "System Events" to get autohide menu bar of dock preferences') == "true", True, 3)
# The keyboard driver's own value, and whether the window server draws without color.
flips("function-keys-toggle", lambda: '"HIDFKeyMode" = 1' in sh("bash", "-c", "ioreg -l -w0 | grep -m1 -o '\"HIDFKeyMode\" = [0-9]' || ioreg -l -w0 | grep -m1 -o '\"HIDFKeyMode\"=[0-9]' | sed 's/=/ = /'"))
MA = ctypes.CDLL("/System/Library/Frameworks/MediaAccessibility.framework/MediaAccessibility")


def filtered():
    """MediaAccessibility's view of the color filter, or the older grayscale switch of the window server."""
    print("   gray:", MA.MADisplayFilterPrefGetCategoryEnabled(1), MA.MADisplayFilterPrefGetType(1), CG.CGDisplayUsesForceToGray(),
          default("com.apple.universalaccess", "grayscale"), sh("defaults", "read", "com.apple.mediaaccessibility"), flush=True)
    return bool(MA.MADisplayFilterPrefGetCategoryEnabled(1))


flips("grayscale-toggle", filtered)


def widgets():
    """Whether the window server shows widgets behind the windows, whatever the setting says."""
    return any(row[2] < 0 for row in windows("Notification Center"))


flips("desktop-icons-toggle", lambda: not flag(MANAGER, "StandardHideDesktopIcons"), True, 2)
flips("desktop-widgets-toggle", widgets, True, 2)
flips("desktop-icons-widgets-toggle",
      lambda: widgets() and not flag(MANAGER, "StandardHideDesktopIcons"), True, 2)

if os.path.exists(probe := os.path.expanduser("~/Desktop/Nitfix probe.txt")): os.remove(probe)

if wanted("hot-corners-toggle"):
    sh("defaults", "write", "com.apple.dock", "wvous-br-corner", "-int", "2")
    sh("killall", "Dock")
    time.sleep(3)

    def works():
        """Pushes the pointer into the corner and looks for Mission Control."""
        for step in range(30): mouse(5, 900 + step * 4.3, 650 + step * 4.1)
        for _ in range(6): mouse(5, 1023.9, 767.9)
        time.sleep(1.5)
        up = any(row[1] == "Spaces Bar" for row in windows("WindowManager"))
        if up:
            key("escape")
            time.sleep(1)
        mouse(5, 500, 400)
        return up

    flips("hot-corners-toggle", works, pause=4)
    sh("defaults", "delete", "com.apple.dock", "wvous-br-corner")
    sh("killall", "Dock")
    time.sleep(2)


if wanted("block-text-drag"):
    with Case("block-text-drag") as case:
        def dragged():
            """Selects the first word, holds it and drags it to the end of the line. Returns whether it moved."""
            sh("killall", "TextEdit")
            time.sleep(1)
            with open("/tmp/nitfix/drag.txt", "w") as file: file.write("alphabet soup is served here")
            sh("open", "-F", "-e", "/tmp/nitfix/drag.txt")
            time.sleep(3)
            osa('tell application "TextEdit"\nactivate\nset bounds of window 1 to {100, 100, 800, 400}\nend tell')
            top = next((row for row in windows("TextEdit") if row[5] > 300), None)
            if top is None: return "no window"
            x, y = top[3] + 30, top[4] + 38
            click(x, y)
            sh("osascript", "-e", 'tell application "System Events" to key code 126 using command down')
            sh("osascript", "-e", 'tell application "System Events" to key code 124 using {option down, shift down}')
            time.sleep(0.5)
            drag(x, y, x + 260, y, hold=0.9)
            dropped.append((round(x + 260), round(y)))
            time.sleep(1)
            return osa('tell application "TextEdit" to get text of document 1')

        CG.CGEventCreate.restype = ctypes.c_void_p
        CG.CGEventCreate.argtypes = CG.CGEventGetLocation.argtypes = [ctypes.c_void_p]
        CG.CGEventGetLocation.restype = Point

        def spot():
            at = CG.CGEventGetLocation(CG.CGEventCreate(None))
            return round(at.x), round(at.y)

        def selects():
            """Drags across the second and third word at once, the way a person selects."""
            bounds = lambda at: [float(n) for n in re.findall(r"-?[\d.]+", osa('tell application "System Events" to tell process "TextEdit" to get value of attribute "AXPosition" of text area 1 of scroll area 1 of window 1'))]
            osa('tell application "System Events" to tell process "TextEdit" to set value of attribute "AXSelectedTextRange" of text area 1 of scroll area 1 of window 1 to {0, 0}')
            left, top = bounds(0)[:2]
            drag(left + 60, top + 8, left + 105, top + 8)
            time.sleep(0.5)
            return osa('tell application "System Events" to tell process "TextEdit" to get value of attribute "AXSelectedText" of text area 1 of scroll area 1 of window 1')

        def choose_word():
            """Selects the first word and returns a point on it."""
            left, top = [float(n) for n in re.findall(r"-?[\d.]+", osa('tell application "System Events" to tell process "TextEdit" to get value of attribute "AXPosition" of text area 1 of scroll area 1 of window 1'))][:2]
            click(left + 25, top + 8)
            sh("osascript", "-e", 'tell application "System Events" to key code 126 using command down')
            sh("osascript", "-e", 'tell application "System Events" to key code 124 using {option down, shift down}')
            time.sleep(0.8)
            return left + 25, top + 8

        def menu_by_dragging():
            """Presses with Control on the selected word, drags to Cut in the menu and lets go there."""
            x, y = choose_word()
            mouse(5, x, y)
            mouse(1, x, y, "ctrl")
            time.sleep(1.5)
            case.shot("menu")
            # Where the screenshot shows Cut. System Events cannot read a menu held open.
            to = x + 25, y + 105
            for step in range(1, 16):
                mouse(6, x + (to[0] - x) * step / 15, y + (to[1] - y) * step / 15, "ctrl")
            time.sleep(0.3)
            mouse(2, *to, "ctrl")
            time.sleep(1)
            return osa('tell application "TextEdit" to get text of document 1')

        def command_click():
            """Holds a Command-click on the selected word and returns the releases that apps get, with their delay."""
            x, y = choose_word()
            heard = []
            began = [0.0]
            Callback = ctypes.CFUNCTYPE(ctypes.c_void_p, ctypes.c_void_p, ctypes.c_uint32, ctypes.c_void_p, ctypes.c_void_p)
            CG.CGEventGetFlags.restype, CG.CGEventGetFlags.argtypes = ctypes.c_uint64, [ctypes.c_void_p]
            CG.CGEventTapCreate.restype = ctypes.c_void_p
            CG.CGEventTapCreate.argtypes = [ctypes.c_uint32, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_uint64, Callback, ctypes.c_void_p]

            def hear(_proxy, kind, event, _info):
                if kind == 2: heard.append((time.time() - began[0], CG.CGEventGetFlags(event)))
                return event

            callback = Callback(hear)
            # At the end of the session's listeners, after Nitfix, and only listening.
            tap = CG.CGEventTapCreate(2, 1, 1, 1 << 2, callback, None)
            if not tap: return "no listener"
            core = ctypes.CDLL("/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation")
            core.CFMachPortCreateRunLoopSource.restype = core.CFRunLoopGetCurrent.restype = ctypes.c_void_p
            core.CFMachPortCreateRunLoopSource.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_long]
            core.CFRunLoopAddSource.argtypes = [ctypes.c_void_p] * 3
            core.CFRunLoopRunInMode.argtypes = [ctypes.c_void_p, ctypes.c_double, ctypes.c_bool]
            mode = ctypes.c_void_p.in_dll(core, "kCFRunLoopDefaultMode")
            core.CFRunLoopAddSource(core.CFRunLoopGetCurrent(), core.CFMachPortCreateRunLoopSource(None, tap, 0), mode)
            mouse(5, x, y)
            began[0] = time.time()
            mouse(1, x, y, "cmd")
            core.CFRunLoopRunInMode(mode, 0.6, False)
            mouse(2, x, y, "cmd")
            core.CFRunLoopRunInMode(mode, 0.6, False)
            return [(delay < 0.4, bool(flags & FLAGS["cmd"])) for delay, flags in heard]

        dropped = []
        plain = "alphabet soup is served here"
        before = dragged()
        case.check("before: dragging a selected word moves it", before != plain and "soup" in before, before)
        case.step("turn block-text-drag on, start TextEdit again and drag a selected word")
        ctl("enable", "block-text-drag")
        time.sleep(0.5)
        case.equal("the text after the same drag", dragged(), plain)
        case.check("the pointer stays where the drag ended", spot() == dropped[-1], (spot(), dropped))
        case.step("hold a Command-click on the selected word for 0.6 seconds")
        case.equal("TextEdit gets one early release, with Command", command_click(), [(True, True)])
        case.step("press with Control on the selected word, drag to Cut in the menu and let go")
        cut = menu_by_dragging()
        case.check("the menu item is used: the word is cut", cut.strip() == "soup is served here", cut)
        chosen = selects()
        case.check("dragging over text still selects it", 2 < len(chosen) < 20 and chosen in plain.replace("alphabet ", ""), chosen)
        case.shot()
        ctl("disable", "block-text-drag")
        after = dragged()
        case.check("turned off again: the word moves", after != plain and "soup" in after, after)
        sh("killall", "TextEdit")

if wanted("textedit-blank-document"):
    with Case("textedit-blank-document") as case:
        sh("killall", "TextEdit")
        count = lambda: osa('tell application "TextEdit" to count documents')

        def start():
            sh("killall", "TextEdit")
            time.sleep(1)
            sh("open", "-F", "-a", "TextEdit")
            time.sleep(4)
            return any(row[5] > 300 and row[6] > 200 for row in windows("TextEdit")), count()

        # Without iCloud the open panel has to be asked for.
        sh("defaults", "write", "com.apple.TextEdit", "NSShowAppCentricOpenPanelInsteadOfUntitledFile", "-bool", "true")
        before = start()
        case.check("before: TextEdit starts with its open panel", before[1] == "0", before)
        sh("killall", "TextEdit")
        time.sleep(1)
        case.step("turn it on, then open TextEdit")
        ctl("enable", "textedit-blank-document")
        time.sleep(1)
        on = start()
        case.check("TextEdit starts with a blank document", on[1] == "1", on)
        case.shot("on")
        ctl("disable", "textedit-blank-document")
        time.sleep(1)
        off = start()
        case.check("off again: TextEdit starts with its open panel", off[1] == "0", off)
        case.shot("off")
        sh("killall", "TextEdit")

if wanted("clear-recent-items"):
    print(ctl("permissions"))
    with Case("clear-recent-items") as case, Hotkey(case) as hotkey:
        lists = os.path.expanduser("~/Library/Application Support/com.apple.sharedfilelist")
        recents = lambda: [name for name in os.listdir(lists) if re.match(r"com\.apple\.LSSharedFileList\.Recent(App|Doc|Serv|Host)", name)]
        with open("/tmp/nitfix/recent-probe.txt", "w") as file: file.write("x")
        sh("open", "-e", "/tmp/nitfix/recent-probe.txt")
        time.sleep(4)
        menu = lambda: osa('tell application "System Events" to tell process "Finder" to get name of every menu item of menu 1 of '
                           'menu item "Recent Items" of menu 1 of menu bar item 1 of menu bar 1')
        osa('tell application "Finder" to activate')
        before = menu()
        case.check("before: Recent Items lists TextEdit", "TextEdit" in before, before)
        hotkey.press(3)
        # The menu is built when it opens.
        click(20, 14)
        time.sleep(1)
        case.shot("menu")
        after = menu()
        case.check("Recent Items no longer lists TextEdit or the file", "error" not in after and "TextEdit" not in after and "recent-probe" not in after, (recents(), after))
        key("escape")
        sh("killall", "TextEdit")

if wanted("start-screen-saver"):
    with Case("start-screen-saver") as case, Hotkey(case) as hotkey:
        running = lambda: sh("pgrep", "-f", "ScreenSaverEngine|LockScreenSaver|legacyScreenSaver") != ""
        case.check("before: no screen saver", not sh("pgrep", "ScreenSaverEngine"))
        hotkey.press(3)
        case.check("the screen saver runs", until(running, 6))
        case.shot()
        mouse(5, 300, 300)
        mouse(5, 420, 380)
        sh("killall", "ScreenSaverEngine")

if wanted("sleep-displays"):
    with Case("sleep-displays") as case, Hotkey(case) as hotkey:
        CG.CGDisplayIsAsleep.restype = ctypes.c_bool
        asleep = lambda: CG.CGDisplayIsAsleep(CG.CGMainDisplayID())
        case.check("before: the display is awake", not asleep())
        hotkey.press(1)
        case.check("the display sleeps", until(asleep, 12), sh("bash", "-c", "pmset -g log | grep -i display | tail -4"))
        sh("caffeinate", "-u", "-t", "1")
        time.sleep(1)

PANES = {
    "open-vpn-filters": r"VPN",
    "open-hide-my-email": r"Hide My Email",
    "open-private-relay": r"Private Relay",
}
for slug, words in PANES.items():
    if wanted(slug):
        with Case(slug) as case, Hotkey(case) as hotkey:
            sh("killall", "System Settings")
            time.sleep(1)
            hotkey.press(7)
            title = [row[1] for row in windows("System Settings")]
            case.check("System Settings shows the pane", any(re.search(words, name) for name in title), title)
            case.shot()
            sh("killall", "System Settings")

if wanted("hidden-accent-colors"):
    with Case("hidden-accent-colors") as case, Hotkey(case) as hotkey:
        accent = lambda: state("hidden-accent-colors")
        case.equal("before", accent(), "default")
        hotkey.press(2)
        frame = next((row for row in windows() if "nitfix" in row[0].lower() and row[5] > 200), None)
        case.check("the color panel opens", frame is not None, windows())
        case.shot("panel")
        parts = tree("nitfix", 6)
        with open(f"{OUT}/accent-tree.txt", "w") as file: file.write(parts)
        row = next((line for line in parts.splitlines() if "iMac orange" in line), "")
        spot = [float(number) for number in re.findall(r"-?[\d.]+", "|".join(row.split("|")[-2:]))]
        if case.check("it offers iMac orange", len(spot) == 4, parts[:800]):
            case.step("click iMac orange")
            click(spot[0] + spot[2] / 2, spot[1] + spot[3] / 2)
            case.shot("picked")
            button = next((line for line in parts.splitlines() if "|Use color|" in line), "")
            spot = [float(number) for number in re.findall(r"-?[\d.]+", "|".join(button.split("|")[-2:]))]
            if case.check("Use color is offered", len(spot) == 4, button):
                case.step("click Use color")
                click(spot[0] + spot[2] / 2, spot[1] + spot[3] / 2)
            case.check("macOS simulates that Mac's color", until(lambda: default("-g", "NSColorSimulatedHardwareEnclosureNumber") == "8", 4),
                       default("-g", "NSColorSimulatedHardwareEnclosureNumber"))
            sh("open", "-a", "System Settings")
            time.sleep(4)
            case.shot("chosen")
            sh("killall", "System Settings")
        ctl("run", "hidden-accent-colors", "--args", '{"color":"default"}')
        case.check("choosing the default removes it", "Error" in default("-g", "NSColorSimulatedHardwareEnclosureNumber"))

if wanted("notes-copy-link"):
    with Case("notes-copy-link") as case, Hotkey(case) as hotkey:
        if os.environ.get("WITHOUT_ACCESSIBILITY"): case.step("deny Nitfix Accessibility and start it again")
        said = osa('tell application "Notes"\nactivate\nset n to make new note with properties {body:"<h1>Nitfix probe</h1>text"}\n'
                   "show n\nend tell", 40)
        time.sleep(4)
        osa('tell application "System Events" to tell process "Notes" to click button "Continue" of sheet 1 of window 1')
        time.sleep(1)
        osa('tell application "Notes" to show (first note whose name is "Nitfix probe")')
        time.sleep(2)
        case.shot()
        sh("pbcopy", stdin="before")
        hotkey.press(4)
        # Other text on the clipboard is never printed.
        link = sh("pbpaste")
        found = re.fullmatch(r"applenotes:note/[0-9A-F-]{36}", link)
        if case.check(f"the clipboard has a link: {link if found else 'no'}", bool(found), said):
            picked = lambda: osa('tell application "Notes" to get id of item 1 of (get selection)')
            first = picked()
            osa('tell application "Notes" to show (make new note with properties {body:"Another note"})')
            time.sleep(2)
            other = picked()
            sh("open", link)
            case.step("select another note, then open the link")
            case.check("opening the link selects the first note again", first != other and until(lambda: picked() == first, 6), (first, other, picked()))
        sh("killall", "Notes")

if wanted("safari-delete-navigation"):
    with Case("safari-delete-navigation") as case:
        for name, body in (("one", '<title>one</title>first'), ("two", '<title>two</title>second')):
            with open(f"/tmp/nitfix/{name}.html", "w") as file: file.write(body)
        # Safari asks before it follows a script from one local file to another, so a server on this machine has them.
        server = subprocess.Popen([sys.executable, "-m", "http.server", "8765", "--bind", "127.0.0.1", "--directory", "/tmp/nitfix"],
                                  stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        until(lambda: "second" in sh("curl", "-s", "-m", "2", "http://127.0.0.1:8765/two.html"), 15)

        def back():
            """Opens two pages in one tab and presses Delete. Returns the page that shows then."""
            sh("killall", "Safari")
            time.sleep(1.5)
            sh("open", "-F", "-a", "Safari", "http://127.0.0.1:8765/one.html")
            page = lambda: osa('tell application "Safari" to get name of front document')
            until(lambda: page() == "one", 15)
            time.sleep(1)
            osa('tell application "Safari"\nactivate\nset URL of front document to "http://127.0.0.1:8765/two.html"\nend tell')
            until(lambda: page() == "two", 15)
            time.sleep(1)
            before = page()
            frame = next((row for row in windows("Safari") if row[5] > 400), None)
            if frame: click(frame[3] + frame[5] / 2, frame[4] + frame[6] * 0.7)
            key("delete")
            time.sleep(1.5)
            return before, page()

        first = back()
        case.check("before: Delete stays on the second page", first == ("two", "two"), first)
        case.step("turn it on, open two pages in Safari and press Delete")
        sh("killall", "Safari")
        ctl("enable", "safari-delete-navigation")
        time.sleep(1)
        on = back()
        case.check("Delete goes back to the first page", on == ("two", "one"), on)
        case.shot()
        sh("killall", "Safari")
        ctl("disable", "safari-delete-navigation")
        time.sleep(1)
        off = back()
        case.check("turned off again: Delete stays on the second page", off == ("two", "two"), off)
        sh("killall", "Safari")
        server.kill()

if wanted("maps-language"):
    with Case("maps-language") as case:
        def menus():
            sh("killall", "Maps")
            time.sleep(1.5)
            sh("open", "-F", "-a", "Maps")
            time.sleep(6)
            return osa('tell application "System Events" to tell process "Maps" to get name of every menu bar item of menu bar 1')

        first = menus()
        case.check("before: the menus are English", "Edit" in first, first)
        sh("killall", "Maps")
        ctl("set", "maps-language", '{"language":"de"}')
        ctl("enable", "maps-language")
        case.step("choose German, turn it on and open Maps")
        time.sleep(1)
        on = menus()
        case.check("the menus are German", "Bearbeiten" in on, on)
        case.shot()
        sh("killall", "Maps")
        ctl("disable", "maps-language")
        time.sleep(1)
        off = menus()
        case.check("turned off again: the menus are English", "Edit" in off, off)
        sh("killall", "Maps")

if wanted("flush-dns"):
    with Case("flush-dns") as case, Hotkey(case) as hotkey:
        since = time.strftime("%Y-%m-%d %H:%M:%S")
        hotkey.press(3)
        case.shot("question")
        # The password of the public VM image. A person types their own.
        case.step("type the administrator password")
        osa('tell application "System Events"\nkeystroke "admin"\nkey code 36\nend tell')
        heard = lambda: sh("log", "show", "--start", since, "--info", "--style", "compact", "--predicate",
                           'process == "mDNSResponder" AND (eventMessage CONTAINS "SIGHUP" OR eventMessage CONTAINS "Purge")')
        case.check("mDNSResponder says it emptied its cache", until(lambda: "mDNSResponder[" in heard(), 12), heard())

print("alerts:", tree("UserNotificationCenter", 3)[:400])
finish("toggles")
