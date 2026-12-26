"""Runs every Nitfix action from a real shortcut with `shortcuts run`. Arguments limit it to those slugs."""
import base64, glob, json, os, plistlib, re, shutil, subprocess, sys, threading, time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "../system"))
from guest import *

WORK = "/tmp/nitfix/work"
REGISTER = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister"


def pick(title): return {"value": title, "title": {"key": title}}  # What the editor saves for a listed answer.


# slug: (intent, arguments, whether it returns something)
CASES = {
    "pick-color": ("PickColor", {}, True),
    "rename-files-with-ai": ("RenameFilesWithAI", {"files": "input"}, True),
    "scan-code-interactive": ("ScanCodeInteractive", {}, True),
    "capture-text": ("CaptureText", {}, True),
    "capture-translate-text": ("CaptureTranslateText", {}, True),
    "get-mail-links": ("GetMailLinks", {}, True), "copy-mail-links": ("CopyMailLinks", {}, False),
    "get-note-links": ("GetNoteLinks", {}, True), "copy-note-links": ("CopyNoteLinks", {}, False),
    "start-cleaning-mode": ("StartCleaningMode", {}, False), "start-cat-mode": ("StartCatMode", {}, False),
    "export-app-settings": ("ExportAppSettings", {"apps": [pick("TextEdit")]}, True),
    "get-auto-quit": ("GetAutoQuit", {}, True), "get-dock-edge-activation": ("GetDockEdgeActivation", {}, True),
    "get-keep-awake": ("GetKeepAwake", {}, True), "get-sound-mute": ("GetSoundMute", {}, True),
    "get-mic-mute": ("GetMicMute", {}, True), "get-media-keys-target": ("GetMediaKeysTarget", {}, True),
    "toggle-finder": ("ToggleFinder", {}, False), "toggle-terminal": ("ToggleTerminal", {}, False),
    "toggle-passwords-window": ("TogglePasswordsWindow", {}, False),
    "toggle-weather-window": ("ToggleWeatherWindow", {}, False),
    "toggle-now-playing-window": ("ToggleNowPlayingWindow", {}, False),
    "show-poof-animation": ("ShowPoofAnimation", {}, False), "isolate-window": ("IsolateWindow", {}, False),
    "get-latest-screenshots": ("GetLatestScreenshots", {"count": 1}, True),
    "cycle-audio-output": ("CycleAudioOutput", {}, True), "cycle-audio-input": ("CycleAudioInput", {}, True),
    "set-default-browser": ("SetDefaultBrowser", {"browser": pick("Testbrowser")}, False),
    "set-folder-color": ("SetFolderColor", {"folders": "input", "color": "#FF8800"}, False),
    "toggle-hidden-files": ("ToggleHiddenFiles", {}, False),
}
# Two-state actions: on, off and toggle, each its own shortcut.
STATES = {"set-auto-quit": "SetAutoQuit", "set-dock-edge-activation": "SetDockEdgeActivation",
          "set-keep-awake": "SetKeepAwake", "set-sound-mute": "SetSoundMute", "set-mic-mute": "SetMicMute",
          "toggle-hot-corners": "ToggleHotCorners", "set-grayscale": "SetGrayscale"}


def spec():
    made = {f"nf-{slug}": [{"action": action, "args": args, "returns": returns}]
            for slug, (action, args, returns) in CASES.items()}
    for slug, action in STATES.items():
        for change in ("On", "Off", "Toggle"):
            made[f"nf-{slug}-{change.lower()}"] = [{"action": action, "args": {"change": pick(change)}}]
    for slug, action in {"set-function-keys": "SetFunctionKeys", "set-ios-notifications": "SetIOSNotifications"}.items():
        for name, value in (("on", True), ("off", False)):
            made[f"nf-{slug}-{name}"] = [{"action": action, "args": {"enabled": value}, "returns": False}]
    for target in ("Music", "Podcasts", "Spotify", "System default"):
        made[f"nf-set-media-keys-target-{target.split()[0].lower()}"] = [
            {"action": "SetMediaKeysTarget", "args": {"target": pick(target)}, "returns": False}]
    for direction in ("Next", "Previous"):
        made[f"nf-switch-space-{direction.lower()}"] = [
            {"action": "SwitchSpace", "args": {"direction": pick(direction)}, "returns": False}]
    for slug in ("export-app-settings", "get-latest-screenshots"):
        encode = {"action": "is.workflow.actions.base64encode", "args": {"WFInput": "previous", "WFEncodeMode": "Encode", "WFBase64LineBreakMode": "None"}}
        made[f"nf-{slug}"].append(encode)
    made["nf-set-default-browser-safari"] = [{"action": "SetDefaultBrowser", "args": {"browser": pick("Safari")}, "returns": False}]
    # Text a person or another action may give.
    made["nf-typed-id"] = [{"action": "SetAutoQuit", "args": {"change": " ON "}}]
    made["nf-typed-wrong"] = [{"action": "SetAutoQuit", "args": {"change": "Banana"}}]
    made["nf-typed-app"] = [{"action": "ExportAppSettings", "args": {"apps": ["No Such App"]}}]
    made["nf-run-action"] = [{"action": "RunNitfixAction", "args": {"action": pick("Toggle hidden files")}, "returns": False}]
    return made


def install():
    # The extension of an earlier lease keeps running after the app is replaced.
    for name in ("NitfixIntents", "Shortcuts", "siriactionsd", "BackgroundShortcutRunner"): sh("killall", "-9", name)
    time.sleep(1)
    with open("/tmp/nitfix/spec.json", "w") as file: json.dump(spec(), file)
    made = sh("python3", f"{HERE}/make.py", "/tmp/nitfix/spec.json")
    sh("killall", "siriactionsd")
    time.sleep(1)
    try:
        return json.loads(made)
    except ValueError:
        sys.exit(f"The shortcuts were not made: {made}")


def allow(by_keys=False):
    """Answers "Allow this shortcut to run actions from Nitfix?", which Shortcuts asks at every run here."""
    box = next((row for row in windows("Shortcuts") if row[1] == "Privacy"), None)
    if box is None: return None
    # The buttons have no accessibility names. Allow is the right one of two. A question about sharing files is
    # taller and has Allow Once in the middle of its bottom row.
    x, y, w, h = box[3:]
    time.sleep(0.3)
    sharing = h > 150
    if by_keys:  # For a question that another window covers.
        key("tab")
        key("space")
        time.sleep(0.5)
        return "running"
    if sharing: click(x + w * 0.5, y + h - 20)
    else: click(x + w * 0.75, y + h * 0.7)
    time.sleep(0.5)
    return "sharing" if sharing else "running"


class Run:
    """A running shortcut."""
    def __init__(self, name, given=None, by_keys=False):
        self.name, self.path = name, f"{WORK}/out-{name}"
        shutil.rmtree(self.path, ignore_errors=True)
        if os.path.exists(self.path): os.remove(self.path)
        # Generated shortcuts are missing from the list that names are looked up in.
        command = ["shortcuts", "run", IDS[f"nf-{name}"], "--output-path", self.path]
        if given: command += ["--input-path", given]
        self.process = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)

        # An action that waits for a selection must not be disturbed later, so answer the questions first.
        end = time.time() + (10 if given else 6)
        while self.process.poll() is None and time.time() < end:
            if allow(by_keys) == ("sharing" if given else "running"): break

    def end(self, seconds=25):
        try:
            said = self.process.communicate(timeout=seconds)[0].strip()
        except subprocess.TimeoutExpired:
            shot(f"hung-{self.name}")
            self.process.kill()
            return "HUNG"
        if self.process.returncode: return f"ERROR {said}"
        if os.path.isfile(self.path):
            with open(self.path, "rb") as file: data = file.read()
            return data.decode(errors="replace").strip() if len(data) < 4000 or b"\n" not in data[:4000] else f"{len(data)} bytes"
        if os.path.isdir(self.path): return ",".join(sorted(os.listdir(self.path)))
        return said or ",".join(map(os.path.basename, glob.glob(f"{self.path}*")))


def go(case, name, given=None, seconds=25):
    case.step(f"shortcuts run nf-{name}" + (f" --input-path {given}" if given else ""))
    return Run(name, given).end(seconds)


def finishes(case, name, given=None, seconds=25):
    said = go(case, name, given, seconds)
    return case.check(f"{name} finishes", said == "", said)


def two_state(slug, read, feature, inverted=False):
    """The getter and the setter of one state, checked against what Nitfix or macOS says."""
    get, change = f"get-{slug}", f"set-{slug}"
    set_directly = lambda now: state(feature, "on" if now != inverted else "off")
    if wanted(change):
        with Case(f"intent.{change}") as case:
            before = read()
            set_directly(False)
            case.check("before: off", until(lambda: not read(), 4), read())
            # Two of each, since a choice that gets lost would toggle.
            for name, now in (("on", True), ("on", True), ("off", False), ("off", False), ("toggle", True), ("toggle", False)):
                case.equal(f"{name} returns", go(case, f"{change}-{name}"), "Yes" if now else "No")
                case.check(f"{name} leaves it {'on' if now else 'off'}", until(lambda: read() == now, 4), read())
            set_directly(before)
    if get in CASES and wanted(get):
        with Case(f"intent.{get}") as case:
            before = read()
            for now in (True, False, True):
                set_directly(now)
                until(lambda: read() == now, 4)
                case.equal(f"returns while {'on' if now else 'off'}", go(case, get), "Yes" if now else "No")
            set_directly(before)


# Loading media/lib.sh compiles this, and also removes the virtual inputs, so it is loaded only once.
def media(command): return sh(os.path.expanduser("~/v/media-drive"), *command.split())
def nitfix_on(slug): return lambda: state(slug) == "on"
def same_file(encoded, path):
    with open(path, "rb") as file: return base64.b64encode(file.read()).decode() == "".join(encoded.split())


os.makedirs(WORK, exist_ok=True)
# A password prompt left by an earlier lease takes every key.
if subprocess.run(["pgrep", "-xq", "SecurityAgent"]).returncode == 0:
    print("closing a password prompt")
    sh("sudo", "killall", "-9", "SecurityAgent")
    sh("sudo", "killall", "authd")
    time.sleep(1.5)
IDS = install()
print(len(IDS), "shortcuts")

two_state("keep-awake", lambda: "nitfix" in sh("pmset", "-g", "assertions").lower() and state("keep-awake") == "on", "keep-awake")
if wanted("typed"):
    with Case("typed-choices") as case:
        state("auto-quit-apps", "off")
        for _ in range(2): case.equal("“ ON ” turns it on", go(case, "typed-id"), "Yes")
        for name in ("typed-wrong", "typed-app"):
            said = go(case, name)
            case.check(f"{name} fails with a reason: {said[:160]}", said.startswith("ERROR"), said)
        case.equal("and changes nothing", state("auto-quit-apps"), "on")
        state("auto-quit-apps", "off")

two_state("auto-quit", nitfix_on("auto-quit-apps"), "auto-quit-apps")
two_state("dock-edge-activation", lambda: state("dock-block-edge-reveal") == "off", "dock-block-edge-reveal", True)
two_state("sound-mute", lambda: osa("output muted of (get volume settings)") == "true", "toggle-sound-mute")
if any(map(wanted, ("get-mic-mute", "set-mic-mute", "cycle-audio-input"))):
    # Two virtual inputs, there for as long as this shell waits for a line.
    devices = subprocess.Popen(["bash", "-c", f". {HERE}/../media/lib.sh; loopback_on 2ch 16ch; echo ready; read; loopback_off"],
                               stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
    for line in devices.stdout:
        if line.strip() == "ready": break
        print("  devices:", line.strip())
    two_state("mic-mute", lambda: media("input-muted").split()[:1] == ["1"], "toggle-mic-mute")
    if wanted("cycle-audio-input"):
        with Case("intent.cycle-audio-input") as case:
            first = media("input")
            other = go(case, "cycle-audio-input")
            case.check(f"returns another input: {first} to {other}", other.startswith("BlackHole") and other != first, other)
            case.check("macOS uses it", until(lambda: media("input") == other, 5), media("input"))
            case.equal("the next run goes back", go(case, "cycle-audio-input"), first)
            case.check("macOS uses that", until(lambda: media("input") == first, 5), media("input"))
    # Its timer keeps the pipe open, so wait for the shell and not for the end of its output.
    devices.stdin.write("done\n")
    devices.stdin.flush()
    devices.wait(90)

two_state("grayscale", lambda: default("com.apple.universalaccess", "grayscale") == "1", "grayscale-toggle")

if wanted("toggle-hot-corners"):
    sh("defaults", "write", "com.apple.dock", "wvous-br-corner", "-int", "14")
    sh("killall", "Dock")
    time.sleep(3)
    corner = lambda: default("com.apple.dock", "wvous-br-corner")
    with Case("intent.toggle-hot-corners") as case:
        for name, value, said in (("off", "1", "No"), ("on", "14", "Yes"), ("toggle", "1", "No"), ("toggle", "14", "Yes")):
            case.equal(f"{name} returns", go(case, f"toggle-hot-corners-{name}"), said)
            case.check(f"the corner after {name} is {value}", until(lambda: corner() == value, 4), corner())
            time.sleep(1.5)
    sh("defaults", "delete", "com.apple.dock", "wvous-br-corner")
    sh("killall", "Dock")
    time.sleep(2)

if wanted("set-function-keys"):
    with Case("intent.set-function-keys") as case:
        # The mode that the keyboard driver itself reports for every keyboard.
        driver = lambda: set(re.findall(r"<key>FnKeyMode</key>\s*<integer>(\d)", sh("hidutil", "dump", "services")))
        for name, value in (("on", "1"), ("off", "0")):
            finishes(case, f"set-function-keys-{name}")
            case.equal(f"the setting after {name}", default("-g", "com.apple.keyboard.fnState"), value)
            case.check(f"the keyboard driver after {name}: {value}", until(lambda: driver() == {value}, 4), driver())

if wanted("set-media-keys-target") or wanted("get-media-keys-target"):
    with Case("intent.set-media-keys-target") as case, Case("intent.get-media-keys-target") as read:
        players = ("Podcasts", "Music", "Spotify")
        # audio/players.sh installs the real Spotify. The key is a posted media key.
        found = [name for name in players if os.path.isdir(f"/Applications/{name}.app") or os.path.isdir(f"/System/Applications/{name}.app")]
        case.equal("the three players are installed", found, list(players))
        for app in ("com.apple.podcasts", "com.spotify.client", "com.apple.Music"):
            sh("bash", "-c", f". {HERE}/../media/lib.sh; grant AppleEvents {app}", timeout=90)
        opened = lambda: [name for name in players if sh("pgrep", "-x", name)]

        def press():
            """Closes the players, presses play and returns which of them opened."""
            for name in players: sh("killall", name)
            until(lambda: not opened(), 8)
            time.sleep(1)
            media("media 16")
            until(opened, 15)
            # The first command waits up to 12 s for a starting player, and would open it again.
            time.sleep(13)
            return opened()

        # Music comes after Podcasts, because macOS itself also opens Music.
        for target, title, effect in (("podcasts", "Podcasts", ["Podcasts"]), ("music", "Music", ["Music"]),
                                      ("spotify", "Spotify", ["Spotify"]), ("system", "System default", ["Music"])):
            finishes(case, f"set-media-keys-target-{target}")
            case.equal(f"after {title}, the play key opens", press(), effect)
            read.equal(f"returns after {target}", go(read, "get-media-keys-target"), title)
        case.equal("after System default, Nitfix leaves the keys alone", state("media-keys-target"), "off")
        for name in players: sh("killall", name)

for slug, bundle in (("toggle-finder", "com.apple.finder"), ("toggle-terminal", "com.apple.Terminal")):
    if wanted(slug):
        with Case(f"intent.{slug}") as case:
            sh("open", "-a", "TextEdit")
            case.check("before: TextEdit is in front", until(lambda: front() == "com.apple.TextEdit", 5), front())
            finishes(case, slug)
            case.check(f"{bundle} is in front", until(lambda: front() == bundle, 8), front())
            time.sleep(1)
            case.shot()
            finishes(case, slug)
            case.check("a second run hides it", until(lambda: front() == "com.apple.TextEdit", 6), front())

if wanted("isolate-window"):
    with Case("intent.isolate-window") as case:
        osa('tell application "Finder"\nactivate\nmake new Finder window\nend tell')
        osa('tell application "TextEdit"\nactivate\nclose every document saving no\nmake new document\nmake new document\nend tell')
        small = lambda: osa('tell application "TextEdit" to count (windows whose miniaturized is true)')
        shown = lambda: osa('tell application "System Events" to get visible of process "Finder"')
        case.check("before: Finder shows and no window is minimized", (small(), shown()) == ("0", "true"), (small(), shown()))
        sh("open", "-a", "TextEdit")
        case.check("before: TextEdit is in front", until(lambda: front() == "com.apple.TextEdit", 5), front())
        time.sleep(1)
        finishes(case, "isolate-window")
        case.check("one of two TextEdit windows is minimized", until(lambda: small() == "1", 5), small())
        case.equal("Finder is visible", shown(), "false")
        case.shot()
        osa('tell application "TextEdit"\nset miniaturized of every window to false\nclose every document saving no\nend tell')

if wanted("switch-space"):
    with Case("intent.switch-space") as case:
        import desk
        if len(desk.spaces()["all"]) < 2: desk.add_space()
        case.check("there are two Spaces", len(desk.spaces()["all"]) > 1, desk.spaces())
        time.sleep(1.5)
        first = space()
        finishes(case, "switch-space-next")
        case.check("next changes the Space", until(lambda: space() != first, 4), (first, space()))
        finishes(case, "switch-space-previous")
        case.check("previous brings the first Space back", until(lambda: space() == first, 4), (first, space()))

if wanted("toggle-hidden-files"):
    import drive as helper
    with Case("intent.toggle-hidden-files") as case:
        folder = f"{WORK}/hidden"
        os.makedirs(folder, exist_ok=True)
        for name in (".secret", "plain"): open(f"{folder}/{name}", "w").close()
        osa(f'tell application "Finder"\nclose windows\nactivate\nopen (POSIX file "{folder}" as alias)\nend tell')
        time.sleep(1.5)
        listed = lambda: ".secret" in helper.ui("dump", "com.apple.finder", check=False)
        case.check("before: the hidden file is not in the window", not listed())
        finishes(case, "toggle-hidden-files")
        case.check("the hidden file is in the window", until(listed, 6))
        case.shot()
        finishes(case, "toggle-hidden-files")
        case.check("a second run hides it again", until(lambda: not listed(), 6))

def icon_color(path):
    """Hue in degrees and saturation in percent of the front of a folder icon."""
    return tuple(map(int, jxa("""ObjC.import('AppKit'); const image = $.NSWorkspace.sharedWorkspace.iconForFile('PATH');
image.setSize({width: 128, height: 128}); const rep = $.NSBitmapImageRep.imageRepWithData(image.TIFFRepresentation);
const c = rep.colorAtXY(Math.floor(rep.pixelsWide * 0.5), Math.floor(rep.pixelsHigh * 0.65)).colorUsingColorSpace($.NSColorSpace.sRGBColorSpace);
Math.round(c.hueComponent * 360) + ' ' + Math.round(c.saturationComponent * 100)""".replace("PATH", path)).split()))


if wanted("set-folder-color"):
    with Case("intent.set-folder-color") as case:
        folder = f"{WORK}/colored"
        shutil.rmtree(folder, ignore_errors=True)
        os.makedirs(folder)
        finishes(case, "set-folder-color", folder)
        case.check("the folder has an icon file", until(lambda: os.path.exists(f"{folder}/Icon\r"), 5), os.listdir(folder))
        hue, strength = icon_color(folder)
        plain = icon_color("/tmp/nitfix")
        case.check(f"the icon is orange (hue {hue}, saturation {strength}); a plain folder has {plain}",
                   abs(hue - 32) <= 12 and strength > 50 and abs(plain[0] - hue) > 60)
        osa(f'tell application "Finder"\nactivate\nset w to make new Finder window to (POSIX file "{WORK}" as alias)\n'
            "set current view of w to icon view\nend tell")
        time.sleep(2)
        case.shot()

if wanted("export-app-settings"):
    with Case("intent.export-app-settings") as case:
        sh("defaults", "write", "com.apple.TextEdit", "NitfixProbe", "7")
        downloads = os.path.expanduser("~/Downloads")
        before = set(os.listdir(downloads))
        said = go(case, "export-app-settings")
        made = [name for name in set(os.listdir(downloads)) - before if name.endswith(".app-settings")]
        if case.check("one file is in Downloads", len(made) == 1, (said, made)):
            path = f"{downloads}/{made[0]}"
            with open(path, "rb") as file: case.check("it holds TextEdit's settings", b"NitfixProbe" in file.read())
            case.check("the shortcut received that file", same_file(said, path), said[:80])
            os.remove(path)
        sh("defaults", "delete", "com.apple.TextEdit", "NitfixProbe")

if wanted("get-latest-screenshots"):
    with Case("intent.get-latest-screenshots") as case:
        desktop = os.path.expanduser("~/Desktop")
        before = set(os.listdir(desktop))
        key("3", "cmd", "shift")
        case.step("press Shift-Command-3")
        fresh = lambda: [n for n in set(os.listdir(desktop)) - before if n.endswith(".png") and not n.startswith(".")]
        made = until(fresh, 12)
        if case.check("macOS saved a screenshot", bool(made)):
            time.sleep(1)
            said = go(case, "get-latest-screenshots")
            path = f"{desktop}/{made[0]}"
            case.check("the shortcut received that picture", same_file(said, path), said[:80])
            os.remove(path)

if wanted("set-default-browser"):
    with Case("intent.set-default-browser") as case:
        home, made = "/Applications/Testbrowser.app", "/tmp/nitfix/Testbrowser.app"
        sh("sudo", "rm", "-rf", home)
        print(sh("osacompile", "-o", made, "-e", "on open location x", "-e", "end open location"))
        with open(f"{made}/Contents/Info.plist", "rb") as file: info = plistlib.load(file)
        info.update({
            "CFBundleIdentifier": "test.browser", "CFBundleName": "Testbrowser",
            "CFBundleURLTypes": [{"CFBundleURLName": "Web", "CFBundleURLSchemes": ["http", "https"]}],
            "CFBundleDocumentTypes": [{"CFBundleTypeName": "HTML", "CFBundleTypeRole": "Viewer",
                                       "LSItemContentTypes": ["public.html", "public.xhtml"]}]})
        with open(f"{made}/Contents/Info.plist", "wb") as file: plistlib.dump(info, file)
        sh("codesign", "--force", "--sign", "-", made)
        sh("sudo", "ditto", made, home)
        sh(REGISTER, "-f", home)
        time.sleep(2)
        # Asks macOS, so that this also works with a release, which has no nitfixctl.
        now = lambda: jxa("ObjC.import('AppKit'); ObjC.unwrap($.NSBundle.bundleWithURL($.NSWorkspace.sharedWorkspace"
                          ".URLForApplicationToOpenURL($.NSURL.URLWithString('https://example.com'))).bundleIdentifier)")
        case.check("before: Safari", "safari" in now().lower(), now())
        said = go(case, "set-default-browser")
        case.check("set-default-browser finishes", said == "", said)
        case.check("the default browser is test.browser", until(lambda: now() == "test.browser", 12), now())
        case.shot()
        finishes(case, "set-default-browser-safari")
        case.check("the default browser is Safari again", until(lambda: "safari" in now().lower(), 12), now())
        sh("sudo", "rm", "-rf", home)

if wanted("show-poof-animation"):
    with Case("intent.show-poof-animation") as case:
        # The puff is white, so it needs something dark behind it.
        osa('tell application "Terminal"\nactivate\nset bounds of window 1 to {100, 60, 900, 640}\nend tell')
        time.sleep(1)
        mouse(5, 500, 400)
        was, seen, frames = state("close-poof"), [], []
        case.step("shortcuts run nf-show-poof-animation with the pointer at 500, 400")
        def film():
            while not done.is_set():
                frames.append(f"{WORK}/poof-{len(frames):02}.png")
                sh("screencapture", "-x", "-R", "400,100,300,300", frames[-1])
        done = threading.Event()
        cameras = [threading.Thread(target=film) for _ in range(3)]
        for camera in cameras: camera.start()
        run = Run("show-poof-animation")
        end = time.time() + 20
        while run.process.poll() is None and time.time() < end:
            found = [row for row in windows() if "nitfix" in row[0].lower()]
            seen += found
        said = run.end()
        case.check("finishes", said == "", said)
        over = any(row[3] <= 500 <= row[3] + row[5] and row[4] <= 400 <= row[4] + row[6] for row in seen)
        case.check("a Nitfix window appeared around the pointer", over, seen[:5])
        time.sleep(0.5)
        done.set()
        for camera in cameras: camera.join()
        sizes = [os.path.getsize(path) for path in frames]
        usual = max(set(sizes), key=sizes.count)
        for index, path in enumerate(sorted(frames, key=lambda path: -abs(os.path.getsize(path) - usual))[:12]):
            shutil.copy(path, f"{OUT}/poof-{index}.png")
        case.equal("the feature's own switch afterwards", state("close-poof"), was)

for slug in ("start-cat-mode", "start-cleaning-mode"):
    if wanted(slug):
        feature = slug.removeprefix("start-")
        with Case(f"intent.{slug}") as case:
            osa('tell application "TextEdit"\nactivate\nclose every document saving no\nmake new document\nend tell')
            time.sleep(1)
            text = lambda: osa('tell application "TextEdit" to get text of document 1')
            key("a")
            time.sleep(0.5)
            case.check("before: a key types", text().lower() == "a", text())
            finishes(case, slug)
            case.check("the mode is on", until(lambda: state(feature) == "on", 5), state(feature))
            key("a")
            time.sleep(0.6)
            case.check("a key does nothing now", text().lower() == "a", text())
            case.shot()
            state(feature, "off")
            time.sleep(0.6)
            key("a")
            time.sleep(0.5)
            case.check("after the end keys type again", text().lower() == "aa", text())
            osa('tell application "TextEdit" to close every document saving no')

BOARD = """ObjC.import('Cocoa'); ObjC.import('CoreImage');
const f = $.CIFilter.filterWithName('CIQRCodeGenerator');
f.setValueForKey($('https://example.com/nitfix').dataUsingEncoding(4), 'inputMessage');
f.setValueForKey('M', 'inputCorrectionLevel');
const image = $.NSImage.alloc.initWithSize({width: 900, height: 700}); image.lockFocus;
$.NSColor.colorWithSRGBRedGreenBlueAlpha(1, 1, 1, 1).set;
$.NSRectFill({origin: {x: 0, y: 0}, size: {width: 900, height: 700}});
$.NSColor.colorWithSRGBRedGreenBlueAlpha(0.2, 0.4, 0.6, 1).set;
$.NSRectFill({origin: {x: 0, y: 0}, size: {width: 450, height: 350}});
$('Hola, buenas tardes amigos').drawAtPointWithAttributes({x: 60, y: 560}, $({NSFont: $.NSFont.systemFontOfSize(56)}));
const rep = $.NSCIImageRep.imageRepWithCIImage(f.outputImage); $.NSGraphicsContext.currentContext.imageInterpolation = 1;
rep.drawInRect({origin: {x: 520, y: 40}, size: {width: 300, height: 300}}); image.unlockFocus;
$.NSBitmapImageRep.imageRepWithData(image.TIFFRepresentation).representationUsingTypeProperties(4, $())
  .writeToFileAtomically('PATH', true)"""

# Downloads English and Spanish.
LANGUAGES = r""". LIB; sheet() { drive tree "System Settings" 20 | grep "$1"; }; missing() { sheet '|Download||\(en_US\|es_ES\)|'; }
open "x-apple.systempreferences:com.apple.Localization-Settings.extension"; sleep 5
drive press "System Settings" "Translation Languages"; until_true 15 eval 'sheet "|es_ES|\|=Spanish" >/dev/null'
for id in en_US es_ES; do missing | grep -q $id && { echo "downloading $id"; drive press "System Settings" $id; sleep 2; }; done
until_true 150 eval 'sheet "=Spanish\|=English (US)" >/dev/null && ! sheet "|\(en_US\|es_ES\)|" >/dev/null'
sheet '=English (US)\|=Spanish' | cut -c1-120; killall "System Settings" """
if any(map(wanted, ("pick-color", "capture-text", "capture-translate-text", "scan-code-interactive"))):
    print("board:", jxa(BOARD.replace("PATH", f"{WORK}/board.png")))
    sh("open", "-a", "Preview", f"{WORK}/board.png")
    time.sleep(3)
    frame = next((row for row in windows("Preview") if row[5] > 300), None)
    shot("board")
    print("Preview window", frame)
    x, y, w, h = frame[3:] if frame else (40, 60, 940, 740)
    top, tall = y + 60, h - 60

    def interactive(slug, act, test, seconds=25):
        if not wanted(slug): return
        with Case(f"intent.{slug}") as case:
            case.step(f"shortcuts run nf-{slug}, then select on the screen")
            for _ in range(2):
                run = Run(slug)
                time.sleep(3)
                # The monthly reminder about screen recording covers the first capture.
                if "AXButton|Allow|" in tree("UserNotificationCenter", 2):
                    osa('tell application "System Events" to tell process "UserNotificationCenter" to click button "Allow" of window 1')
                    run.process.kill()
                    key("escape")
                    time.sleep(2)
                    continue
                act()
                said = run.end(seconds)
                if "is not downloaded" not in said: break
                print("languages:", sh("bash", "-c", LANGUAGES.replace("LIB", f"{HERE}/../media/lib.sh"), timeout=150))
                sh("open", "-a", "Preview")
                time.sleep(2)
            case.check(f"returns what was selected: {said[:80]}", test(said), said)

    def sample():
        mouse(5, x + w * 0.2, top + tall * 0.7)
        time.sleep(0.5)
        click(x + w * 0.2, top + tall * 0.7)

    line = lambda: drag(x + 10, top + 5, x + w - 20, top + tall * 0.45)
    code = lambda: drag(x + w * 0.53, top + tall * 0.45, x + w - 15, top + tall - 10)
    interactive("pick-color", sample, lambda said: bool(re.fullmatch(r"#3[0-9A-F]6[0-9A-F]9[0-9A-F]", said)))
    interactive("capture-text", line, lambda said: "Hola, buenas tardes amigos" in said)
    interactive("scan-code-interactive", code, lambda said: said == "https://example.com/nitfix")
    interactive("capture-translate-text", line, lambda said: "afternoon" in said.lower(), 90)
    sh("killall", "Preview")

if any(map(wanted, ("get-note-links", "copy-note-links"))):
    osa('tell application "Notes"\nactivate\nset n to make new note with properties {body:"<h1>Nitfix probe</h1>text"}\n'
        "show n\nend tell", 40)
    time.sleep(4)
    shot("notes")
    with Case("intent.get-note-links") as case:
        said = go(case, "get-note-links")
        case.check(f"returns one link: {said[:90]}", said.startswith(("applenotes:", "notes:")) and "\n" not in said, said)
    with Case("intent.copy-note-links") as case:
        sh("pbcopy", stdin="before")
        finishes(case, "copy-note-links")
        # Other text on the clipboard is never printed.
        found = re.fullmatch(r"applenotes:note/[0-9A-F-]{36}", sh("pbpaste"))
        case.check(f"the clipboard has the link: {found[0] if found else 'no'}", bool(found))

if any(map(wanted, ("get-mail-links", "copy-mail-links"))):
    import mail_account
    helper = {"__name__": "helper"}
    exec(open(f"{HERE}/../mail/copy-link.py").read().split("\n\nd.run_cases(")[0], helper)
    mail_account.account()
    if helper["OTHER"] not in helper["mail"]("subject of every message of inbox"): helper["deliver"]()
    helper["mail"]("check for new mail")
    until(lambda: helper["OTHER"] in helper["mail"]("subject of every message of inbox"), 60)
    helper["mail"]("set selected mailboxes of message viewer 1 to {inbox}")
    time.sleep(1)
    if '"Turn Off"' in helper["d"].ui("dump", "com.apple.mail", check=False):
        helper["d"].ui("press", "com.apple.mail", "Turn Off", "AXButton")
        time.sleep(1)
        time.sleep(2)
    print("inbox:", helper["mail"]("subject of every message of inbox"))
    until(lambda: helper["OTHER"][:12] in helper["d"].ui("dump", "com.apple.mail"), 15)
    helper["pick"](helper["OTHER"])
    shot("mail")
    link = "message://%3cnitfix-two@example.com%3e"
    if wanted("get-mail-links"):
        with Case("intent.get-mail-links") as case: case.equal("returns the link of the selected message", go(case, "get-mail-links"), link)
    if wanted("copy-mail-links"):
        with Case("intent.copy-mail-links") as case:
            sh("pbcopy", stdin="before")
            finishes(case, "copy-mail-links")
            # Other text on the clipboard is never printed.
            case.check(f"the clipboard has {link}", sh("pbpaste") == link)
    sh("killall", "Mail")

EXTRAS = "/System/Applications/{}.app/Contents/Library/LoginItems/{}.app"


def play():
    import wave
    path = f"{WORK}/long.wav"
    with wave.open(path, "wb") as sound:
        sound.setparams((1, 2, 8000, 0, "NONE", ""))
        sound.writeframes((b"\0\0" * 10 + b"\0\4" * 10) * 400 * 600)
    sh("open", "-a", "QuickTime Player", path)
    until(lambda: windows("QuickTime Player"), 60)
    time.sleep(2)
    playing = lambda: "QuickTime" in sh("pmset", "-g", "assertions")
    for _ in range(3):
        if until(playing, 4): break
        key("space")
    print("   playing:", playing(), "front", front())
    time.sleep(3)


# slug: (what puts the item into the menu bar, the process that shows its window)
WINDOWS = {
    "toggle-passwords-window": (lambda: sh("open", EXTRAS.format("Passwords", "PasswordsMenuBarExtra")), "Passwords"),
    "toggle-weather-window": (lambda: sh("open", EXTRAS.format("Weather", "WeatherMenu")), "Weather"),
    "toggle-now-playing-window": (play, "MenuBarAgent"),
}
for slug, (prepare, owner) in WINDOWS.items():
    if wanted(slug):
        with Case(f"intent.{slug}") as case:
            prepare()
            time.sleep(4)
            opened = lambda: [row for row in windows() if row[0].startswith(owner) and row[2] in (25, 101) and row[6] >= 100]
            case.check("before: closed", not opened(), opened())
            for turn, shows in enumerate((True, False, True)):
                case.step(f"shortcuts run nf-{slug}, run {turn + 1}")
                # The Passwords window covers the question, so Tab and Space answer it.
                said = Run(slug, by_keys=owner == "Passwords" and not shows).end()
                case.check(f"run {turn + 1} finishes", said == "", said)
                what = f"run {turn + 1} {'opens' if shows else 'closes'} it"
                case.check(what, until(lambda: bool(opened()) == shows, 6), opened())
                time.sleep(2)
                case.check(f"{what}, and it stays so", bool(opened()) == shows, opened())
                case.shot(str(turn + 1))
        for name in ("QuickTime Player", "WeatherMenu", "PasswordsMenuBarExtra"): sh("killall", name)

if wanted("cycle-audio-output"):
    with Case("intent.cycle-audio-output") as case:
        case.step("add a second output device")
        sh("bash", "-c", f". {HERE}/../media/lib.sh", timeout=90)
        print(media("second-output"))
        first = media("output")
        other = go(case, "cycle-audio-output")
        case.check(f"returns another device: {first} to {other}", other in ("Second Output", "Apple Virtual Sound Device") and other != first, other)
        case.check("macOS uses it", until(lambda: media("output") == other, 5), media("output"))
        case.equal("the next run goes back", go(case, "cycle-audio-output"), first)
        case.check("macOS uses that", until(lambda: media("output") == first, 5), media("output"))
    for line in media("outputs").splitlines():
        if "Second" in line: media(f"remove-output {line.split()[0]}")

if wanted("rename-files-with-ai"):
    with Case("intent.rename-files-with-ai") as case:
        given = f"{WORK}/rename.png"
        sh("screencapture", "-x", given)
        said = go(case, "rename-files-with-ai", given)
        case.check(f"returns a result: {said[:80]}", bool(said) and not said.startswith(("ERROR", "HUNG")), said)

if wanted("set-ios-notifications"):
    with Case("intent.set-ios-notifications") as case:
        def switch():
            """The switch in System Settings. No iPhone is connected."""
            sh("open", "x-apple.systempreferences:com.apple.Notifications-Settings.extension?RemoteNotifications")
            time.sleep(5)
            lines = sh(os.path.expanduser("~/v/media-drive"), "tree", "System Settings", "16").splitlines()
            at = next((n for n, line in enumerate(lines) if "=Allow notifications from iPhone" in line), None)
            now = next((line.rsplit("=", 1)[-1] for line in lines[at:] if "AXSwitch" in line), None) if at is not None else None
            sh("killall", "System Settings")
            until(lambda: not sh("pgrep", "-x", "System Settings"), 8)
            time.sleep(1)
            return now

        sh("bash", "-c", f". {HERE}/../media/lib.sh", timeout=90)
        first = switch()
        case.check(f"macOS has the switch, now {first}", first in ("0", "1"), first)
        # Two of each, since a choice that gets lost would toggle.
        for name, value in (("on", "1"), ("on", "1"), ("off", "0"), ("off", "0")):
            finishes(case, f"set-ios-notifications-{name}", seconds=30)
            until(lambda: sh("pgrep", "-x", "System Settings"), 5)
            until(lambda: not sh("pgrep", "-x", "System Settings"), 15)
            time.sleep(1)
            case.equal(f"the switch in System Settings after {name}", switch(), value)
        if first == "1": go(case, "set-ios-notifications-on")

print("alerts:", tree("UserNotificationCenter", 3)[:500])
finish("shortcuts")
