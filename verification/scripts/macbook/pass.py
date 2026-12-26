"""One unattended pass on a real Mac over ssh: pass.py [slug...] | restore. See README.md in this folder.

Every value is read by this program, not by Nitfix. Settings go to a file first and come back at the end, also after an
error or a lost connection; `restore` does the same later. Rows that need Full Disk Access run only when named."""
import json, os, re, signal, subprocess, sys, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from device import CTL, FOLDER, PRIVATE, Harness, KeyLight, Screen, Volume, ctl, function_mode, idle, locked, sh

SAVED = f"{FOLDER}/saved.json"
RESULTS = f"{FOLDER}/results.json"
APART = {"textedit-blank-document"}
ROWS = {}
screen, light, volume = Screen(), KeyLight(), Volume()
levels = {"screen": screen, "light": light, "volume": volume}


class Skip(Exception):
    pass


def row(slug):
    def add(function):
        ROWS[slug] = function
        return function
    return add


class Case:
    def __init__(self, slug, harness):
        self.slug, self.harness, self.seen, self.failed = slug, harness, [], []

    def check(self, text, good, found=""):
        print(f"  {'ok' if good else 'NO'}  {text}  {found}", flush=True)
        (self.seen if good else self.failed).append(f"{text} ({found})" if found != "" else text)

    def note(self, text):
        print(f"      {text}", flush=True)
        self.seen.append(text)

    def use(self, **options):
        ctl("set", self.slug, json.dumps({key.replace("_", "-"): value for key, value in options.items()}))
        time.sleep(0.4)

    def on(self):
        ctl("enable", self.slug)
        time.sleep(0.5)

    def hotkey(self):
        """F6 is a shortcut that the harness may press."""
        ctl("hotkey", self.slug, "f6")
        time.sleep(0.4)

    def press(self):
        self.harness.ask("function 6")

    def off(self):
        ctl("disable", self.slug)
        ctl("hotkey", self.slug, "none")
        time.sleep(0.4)


def until(good, seconds):
    end = time.time() + seconds
    while time.time() < end:
        if good():
            return True
        time.sleep(0.25)
    return bool(good())


def moved(level, action, start=0.5):
    """How far `action` moves a level, in 64ths. The start is the middle unless told otherwise."""
    level.set(start)
    until(lambda: abs(level.get() - start) < 0.002, 3)
    before = level.get()
    action()
    time.sleep(0.9)
    return round((level.get() - before) * 64, 1)


def running(name):
    return subprocess.run(["pgrep", "-x", name], capture_output=True).returncode == 0


def near(found, wanted):
    return all(abs(one - other) <= 0.3 for one, other in zip(found, wanted))


def key_steps(case, level, up, down):
    """Both directions, plain and with Option, in both step sizes and with the feature off."""
    if not level.there():
        raise Skip(f"this Mac cannot change its {level.name}")

    def both(option=False):
        return [moved(level, lambda: case.harness.media(code, option)) for code in (up, down)]

    found = both()
    case.check("Without the feature a key press is a full step, 4/64", near(found, (4, -4)), found)
    for step, size in (("half", 2), ("quarter", 1)):
        case.use(step=step)
        case.on()
        found = both()
        case.check(f"{step.capitalize()} steps move it by {size}/64", near(found, (size, -size)), found)
        found = both(True)
        case.check(f"{step.capitalize()} steps: Option gives the full step", near(found, (4, -4)), found)
    case.off()
    found = both()
    case.check("Once off, a key press is a full step again", near(found, (4, -4)), found)


def slides(case, level):
    if not level.there():
        raise Skip(f"this Mac cannot change its {level.name}")

    def both(x, fingers=1):
        return [moved(level, lambda: case.harness.slide(x, *way, fingers)) for way in ((0.3, 0.5), (0.5, 0.3))]

    def follows(found):
        return found[0] > 3 and found[1] < -3

    def nothing(found):
        return all(abs(one) < 0.3 for one in found)

    found = both(0.98)
    case.check("Without the feature a slide changes nothing", nothing(found), found)
    case.use(gesture="right-side")
    case.on()
    for side, x, other in (("right-side", 0.98, 0.02), ("left-side", 0.02, 0.98)):
        case.use(gesture=side)
        found = both(x)
        case.check(f"{side}: it follows the finger up and down", follows(found), found)
        found = both(other) + both(0.5)
        case.check(f"{side}: the other side and the middle do nothing", nothing(found), found)
    for fingers in (3, 4, 5):
        case.use(gesture=f"swipe-{fingers}")
        found = both(0.3, fingers)
        case.check(f"{fingers} fingers: it follows the swipe up and down", follows(found), found)
        found = both(0.3, fingers - 1)
        case.check(f"{fingers} fingers: one finger fewer does nothing", nothing(found), found)
    case.use(gesture="right-side", sensitivity=2)
    low = both(0.98)
    case.use(gesture="right-side", sensitivity=10)
    high = both(0.98)
    case.check("A higher sensitivity moves it further", 0 < low[0] < high[0] and high[1] < low[1] < 0, f"{low} at 2, {high} at 10")
    case.use(gesture="right-side", require_shift=True)
    found = both(0.98)
    case.check("With Shift required, a slide alone does nothing", nothing(found), found)
    case.harness.ask("shift down")
    found = both(0.98)
    case.harness.ask("shift up")
    case.check("With Shift held it follows the finger", follows(found), found)
    case.off()
    found = both(0.98)
    case.check("Once off, a slide changes nothing", nothing(found), found)


@row("volume-key-steps")
def volume_keys(case):
    key_steps(case, volume, 0, 1)


@row("brightness-key-steps")
def brightness_keys(case):
    key_steps(case, screen, 2, 3)


@row("trackpad-volume")
def volume_slides(case):
    slides(case, volume)


@row("trackpad-brightness")
def brightness_slides(case):
    slides(case, screen)


def banner(since):
    """What Control Center wrote about the key light and its indicator since then."""
    start = time.strftime("%Y-%m-%d %H:%M:%S", time.localtime(since))
    about = 'process == "ControlCenter" AND eventMessage CONTAINS[c] "KeyboardBrightness"'
    said = sh("log", "show", "--start", start, "--style", "compact", "--predicate", about, timeout=60)
    return [line.split("] ", 1)[-1][:160] for line in said.splitlines()[1:]]


def key_light(case, sign):
    if not light.there():
        raise Skip("this Mac has no built-in key light")
    case.note(f"key light {light.get():.3f}, {light.state()}")
    case.on()
    case.hotkey()
    case.use(indicator=False)
    found = moved(light, case.press)
    case.check("The shortcut moves it by 10%", abs(found - sign * 6.4) <= 0.4, f"{found}/64")
    end = 0.95 if sign > 0 else 0.05
    found = moved(light, case.press, end)
    case.check("It stops at the end of the range", abs(found - sign * 3.2) <= 0.4, f"{found}/64 from {end}")
    case.use(indicator=True)
    since = time.time()
    found = moved(light, case.press)
    case.check("With the indicator option it moves by one native step, 4/64", abs(found - sign * 4) <= 0.4, f"{found}/64")
    time.sleep(1.5)
    said = banner(since)
    shown = any("Did present banner" in line and "true" in line for line in said)
    case.check("macOS wrote that it showed its indicator", shown, said)
    case.off()
    found = moved(light, case.press)
    case.check("Without the shortcut nothing changes", abs(found) < 0.3, f"{found}/64")


@row("keyboard-brightness-up")
def light_up(case):
    key_light(case, 1)


@row("keyboard-brightness-down")
def light_down(case):
    key_light(case, -1)


@row("function-keys-toggle")
def function_keys(case):
    """The keyboard turns F1 into the brightness key before an event exists, so a posted F1 always stays F1.
    This row proves the driver's setting. That the key follows it is something a person has to see."""
    first = function_mode()
    if first is None:
        raise Skip("the keyboard driver does not tell its mode")
    case.on()
    case.hotkey()
    posted = []
    for wanted in (1 - first, first):
        case.press()
        good = until(lambda: function_mode() == wanted, 5)
        case.check(f"The shortcut sets the driver to {wanted}", good, function_mode())
        said = ctl("run", case.slug, "--args", '{"state":"get"}')
        case.check("Nitfix agrees", said == ("on" if wanted else "off"), said)
        if screen.there():
            posted.append(moved(screen, lambda: case.harness.ask("function 1")))
    if posted:
        case.note(f"a posted F1 moved the screen brightness by {posted}; this says nothing about the real key")
    case.off()


def labels(key):
    """How System Settings writes a name in the languages of this Mac."""
    file = PRIVATE + "iCloudSettings.framework/Versions/A/Resources/Localizable-iCloud.loctable"
    languages = re.findall(r"[A-Za-z][\w-]*", sh("defaults", "read", "-g", "AppleLanguages")) + ["en"]
    tables = dict.fromkeys(name for one in languages for name in (one.replace("-", "_"), one.split("-")[0]))
    done = [subprocess.run(["plutil", "-extract", f"{table}.{key}", "raw", "-o", "-", file], capture_output=True, text=True) for table in tables]
    return list(dict.fromkeys(one.stdout.strip() for one in done if one.returncode == 0))


def pane(case, titles):
    """Opens a pane with the shortcut and looks for its heading. The harness only tells what kind of element shows the
    name. A button with that name is the page before the pane."""
    ask = case.harness.ask

    def places():
        return [place for title in titles for place in ask(f"find settings {title}").split(", ") if place != "no"]

    def shown():
        return any(place in ("title", "AXHeading", "AXHeading in sheet", "AXStaticText in sheet") for place in places())

    if running("System Settings"):
        raise Skip("System Settings is open; quit it first")
    case.note(f"looking for {titles}")
    case.on()
    case.hotkey()
    try:
        case.press()
        case.check("The shortcut opens System Settings", until(lambda: running("System Settings"), 10))
        case.check("It shows the heading of the pane", until(shown, 25), places())
        time.sleep(2)
        case.check("The pane stays", shown(), places())
    finally:
        case.off()
        ask("quit settings")
        until(lambda: not running("System Settings"), 8)


@row("open-hide-my-email")
def hide_my_email(case):
    pane(case, labels("HIDE_MY_EMAIL"))


@row("open-private-relay")
def private_relay(case):
    pane(case, labels("PRIVATE_RELAY"))


@row("textedit-blank-document")
def textedit(case):
    ask = case.harness.ask
    if running("TextEdit"):
        raise Skip("TextEdit is open; quit it first")

    def opened():
        # Nitfix looks for a running TextEdit 1.2 seconds after a change, to offer a restart. Opening it earlier brings
        # up that question.
        time.sleep(2)
        sh("open", "-a", "TextEdit")
        until(lambda: ask("documents") != "documents 0 blank 0 other 0", 8)
        time.sleep(2)
        found = ask("documents")
        ask("quit textedit")
        if not until(lambda: not running("TextEdit"), 8):
            raise RuntimeError("TextEdit did not quit")
        time.sleep(1)
        return found

    found = opened()
    case.check("Without the feature TextEdit starts with its file window", found == "documents 0 blank 0 other 1", found)
    case.on()
    try:
        found = opened()
        case.check("With it TextEdit starts with one empty document", found == "documents 1 blank 1 other 0", found)
    finally:
        case.off()
    found = opened()
    case.check("Once off, the file window is back", found == "documents 0 blank 0 other 1", found)


def save():
    if os.path.exists(SAVED):
        print("an earlier pass did not finish; its settings come back first", flush=True)
        restore()
    state = {name: [level.get(), level.automatic()] for name, level in levels.items() if level.there()}
    state["function"] = function_mode()
    with open(SAVED, "w") as file:
        json.dump(state, file)
    print("saved", state, flush=True)


def restore():
    if not os.path.exists(SAVED):
        return
    with open(SAVED) as file:
        state = json.load(file)
    if state["function"] is not None and function_mode() != state["function"]:
        ctl("run", "function-keys-toggle", "--args", json.dumps({"state": "on" if state["function"] else "off"}))
    for name, level in levels.items():
        if name in state and level.there():
            level.set(state[name][0])
            if state[name][1] is not None:
                level.set_automatic(state[name][1])
    time.sleep(1)
    now = {name: [level.get(), level.automatic()] for name, level in levels.items() if name in state}
    print("restored", now, "function keys", function_mode(), flush=True)
    os.remove(SAVED)


def main(names):
    if names == ["restore"]:
        return restore()
    unknown = [name for name in names if name not in ROWS]
    if unknown:
        sys.exit(f"unknown: {unknown}; known: {list(ROWS)}")
    if locked():
        sys.exit("The Mac is locked. Log in and leave it unlocked.")
    if not os.environ.get("ANYTIME") and idle() < 20:
        sys.exit("Someone is using this Mac. Try again when nobody has touched it for 20 seconds.")
    harness = Harness()
    if harness.ask("trusted") != "yes":
        sys.exit("Nitfix does not have the Accessibility permission.")
    for name in (signal.SIGHUP, signal.SIGTERM):
        signal.signal(name, lambda *_: sys.exit("stopped"))
    awake = subprocess.Popen(["caffeinate", "-dimsu", "-w", str(os.getpid())])
    results = {}
    try:
        save()
        for level in levels.values():
            if level.there():
                level.set_automatic(False)
        for slug in names or [slug for slug in ROWS if slug not in APART]:
            print(slug, flush=True)
            case, verdict = Case(slug, harness), "FAIL"
            try:
                ROWS[slug](case)
                verdict = "FAIL" if case.failed else "PASS"
            except Skip as reason:
                verdict = "SKIP"
                case.note(str(reason))
            except Exception as error:
                case.failed.append(f"{type(error).__name__}: {error}")
            finally:
                case.off()
                results[slug] = {"result": verdict, "seen": case.seen, "failed": case.failed}
            print(f"{verdict} {slug}", flush=True)
    finally:
        for name in (signal.SIGHUP, signal.SIGTERM):
            signal.signal(name, signal.SIG_IGN)
        restore()
        awake.terminate()
        with open(RESULTS, "w") as file:
            json.dump({"macos": sh("sw_vers", "-productVersion"), "rows": results}, file, indent=1, ensure_ascii=False)
    return any(result["result"] == "FAIL" for result in results.values())


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
