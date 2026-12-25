"""Drives the toggles, apple-apps and system groups with real hotkeys. Arguments limit it to those slugs."""
import os, re, sys, time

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
flips("dark-mode-toggle", lambda: osa('tell application "System Events" to get dark mode of appearance preferences') == "true", True, 2)
flips("menu-bar-autohide-toggle", lambda: osa('tell application "System Events" to get autohide menu bar of dock preferences') == "true", True, 3)
flips("function-keys-toggle", lambda: flag("-g", "com.apple.keyboard.fnState"))
flips("grayscale-toggle", lambda: flag("com.apple.universalaccess", "grayscale"))
flips("desktop-icons-toggle", lambda: not flag(MANAGER, "StandardHideDesktopIcons"), True, 2)
flips("desktop-widgets-toggle", lambda: not flag(MANAGER, "StandardHideWidgets"), True, 2)
flips("desktop-icons-widgets-toggle",
      lambda: not (flag(MANAGER, "StandardHideDesktopIcons") and flag(MANAGER, "StandardHideWidgets")), True, 2)

if wanted("hot-corners-toggle"):
    sh("defaults", "write", "com.apple.dock", "wvous-br-corner", "-int", "14")
    sh("killall", "Dock")
    time.sleep(3)
    flips("hot-corners-toggle", lambda: default("com.apple.dock", "wvous-br-corner") == "14", pause=3)
    sh("defaults", "delete", "com.apple.dock", "wvous-br-corner")
    sh("killall", "Dock")
    time.sleep(2)


def behavior(slug, domain, name, changed):
    """A switch that writes a setting and puts the earlier one back."""
    if not wanted(slug): return
    with Case(slug) as case:
        before = default(domain, name)
        case.step(f"turn {slug} on")
        case.check("turns on", "rror" not in ctl("enable", slug), ctl("list"))
        case.check(f"{name} changed", until(lambda: changed(default(domain, name)), 5), default(domain, name))
        time.sleep(1.5)
        case.shot()
        case.step(f"turn {slug} off")
        ctl("disable", slug)
        case.check("turning it off brings the earlier setting back", until(lambda: default(domain, name) == before, 5), default(domain, name))


behavior("block-text-drag", "-g", "NSDragAndDropTextDelay", lambda value: value == "100000")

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
        after = until(lambda: "TextEdit" not in menu() and menu(), 8)
        case.check("Recent Items is empty", bool(after) and "recent-probe" not in str(after), (menu(), recents()))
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
        slept = lambda: "Display is turned off" in sh("bash", "-c", "pmset -g log | tail -25")
        case.check("before: the display was not just turned off", not slept())
        hotkey.press(3)
        case.check("the power log says the display is turned off", until(slept, 8), sh("bash", "-c", "pmset -g log | tail -4"))
        sh("caffeinate", "-u", "-t", "1")
        time.sleep(1)

PANES = {
    "open-vpn-filters": r"VPN",
    "open-hide-my-email": r"Hide My Email|Sign in|Apple Account",
    "open-private-relay": r"Private Relay|Sign in|Apple Account",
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
            case.check("macOS simulates that Mac's color", until(lambda: default("-g", "NSColorSimulatedHardwareEnclosureNumber") == "8", 4),
                       default("-g", "NSColorSimulatedHardwareEnclosureNumber"))
            sh("open", "-a", "System Settings")
            time.sleep(4)
            case.shot("chosen")
            sh("killall", "System Settings")
        ctl("run", "hidden-accent-colors", "--args", '{"color":"default"}')
        case.check("choosing the default removes it", "does not exist" in default("-g", "NSColorSimulatedHardwareEnclosureNumber"))

if wanted("notes-copy-link"):
    with Case("notes-copy-link") as case, Hotkey(case) as hotkey:
        said = osa('tell application "Notes"\nactivate\nset n to make new note with properties {body:"<h1>Nitfix probe</h1>text"}\n'
                   "show n\nend tell", 40)
        time.sleep(5)
        case.shot()
        sh("pbcopy", stdin="before")
        hotkey.press(4)
        link = sh("pbpaste")
        if case.check(f"the clipboard has a link: {link[:90]}", link.startswith(("applenotes:", "notes:")), (link, said)):
            sh("killall", "Notes")
            time.sleep(1)
            sh("open", link)
            time.sleep(5)
            chosen = osa('tell application "Notes" to get name of selection')
            case.check("opening the link selects that note", "Nitfix probe" in chosen, chosen)
        sh("killall", "Notes")

print("alerts:", tree("UserNotificationCenter", 3)[:400])
finish("toggles")
