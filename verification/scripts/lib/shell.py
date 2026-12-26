"""The Nitfix app itself, driven only through its window and menu, so it also works on a release without nitfixctl."""
import json, shutil, subprocess, time

import drive as d

APP = "io.github.itsthangtran.nitfix"
EXTENSION = f"{APP}.finder"
DATA = d.HOME / "Library/Application Support/Nitfix"
SETTINGS = DATA / "settings.json"
W = 13

RECOMMENDED = {"finder-cut-paste", "option-n-new-file", "guard-command-q", "dock-click-active-app", "unminimize-on-activate", "block-music-launch"}
OTHER_FIXES = {"quit-on-last-window", "green-button-fill", "screenshot-copy", "screenshot-auto-preview"}
# Everything that waits for a click: the actions, then the Finder items.
ON_CLICK = {
    "capture-text", "scan-code-screen", "pick-color",
    "keep-awake", "toggle-mic-mute", "cycle-audio-output", "clear-all-notifications", "eject-all-disks", "desktop-icons-toggle",
    "finder-menu.open-in-terminal", "finder-menu.open-in-app", "finder-menu.copy-path", "finder-menu.new-text-file",
}
MENU = ["Keep the Mac awake", "Mute the microphone", "Next sound output", "Clear all notifications", "Eject all disks", "Show desktop icons", "Copy text from the screen", "Scan a code on the screen", "Pick a color"]
APP_ROWS = ["Settings…", "Launch at login", "Quit Nitfix"]
FOOT = {"turn-on", "choose-launch-at-login", "finish"}


def pid():
    return d.sh("pgrep", "-x", "nitfix", check=False)


def window():
    return next((one for one in json.loads(d.ui("windows", APP)) if one["w"] > 300), None)


def texts():
    return json.loads(d.ui("texts", APP))


def menu_rows():
    return json.loads(d.tray())


def stop():
    subprocess.run(["pkill", "-x", "nitfix"])
    d.until("the running copy to end", lambda: not pid(), 15)


def launch(clean=False):
    """Starts the app as a person does. `clean` makes it the first launch."""
    stop()
    if clean:
        shutil.rmtree(DATA, ignore_errors=True)
    d.sh("open", "/Applications/Nitfix.app")
    d.until("Nitfix to start", pid, 15)


def first_screen():
    d.until("the first screen", lambda: window() and "Welcome to Nitfix" in texts(), 15)
    time.sleep(0.5)


def has(key):
    return f'identifier="{key}"' in d.ui("dump", APP)


def reveal(key):
    """Scrolls the page until the control is inside the window, clear of its title bar and foot."""
    for _ in range(40):
        line = next((line for line in d.ui("dump", APP).splitlines() if f'identifier="{key}"' in line), None)
        if not line:
            raise d.Failed(f"{key} is not in the window")
        frame = window()
        _, y, _, h = d.rect(line)
        top, bottom = frame["y"] + 50, frame["y"] + frame["h"] - (0 if key in FOOT else 60)
        if top <= y and y + h <= bottom:
            return
        d.ui("scroll", int(frame["x"] + 150), int(frame["y"] + frame["h"] / 2), 160 if y > top else -160)
        time.sleep(0.3)
    raise d.Failed(f"{key} cannot be scrolled into view")


def press(key):
    reveal(key)
    d.ui("press", APP, key)
    time.sleep(0.2)


def value(key):
    return d.ui("value", APP, key) == "1"


def chosen():
    return {slug for slug in RECOMMENDED | OTHER_FIXES if value(f"choose-{slug}")}


def saved():
    """The features that the saved settings turn on."""
    try:
        return {slug for slug, entry in json.loads(SETTINGS.read_text())["features"].items() if entry.get("enabled")}
    except FileNotFoundError:
        return set()


def open_window():
    d.tray("Settings…")
    d.until("the window in front", lambda: window() and d.ui("front") == APP)
    time.sleep(0.5)


def close(how="Command+W"):
    if how == "Command+W":
        d.ui("key", W, "cmd")
    else:
        line = next(line for line in d.ui("dump", APP).splitlines() if "AXCloseButton" in line)
        x, y, w, h = d.rect(line)
        d.ui("click", x + w // 2, y + h // 2)
    d.until("the window to close", lambda: not window())


def login_item():
    text = d.sh("bash", "-c", "sudo sfltool dumpbtm | grep -A9 -E 'Name: +Nitfix' | grep -m1 Disposition", check=False)
    return "[enabled" in text


def set_extension(election):
    d.sh("pluginkit", "-e", election, "-i", EXTENSION)
    time.sleep(1)


def main(checks, wanted=()):
    """Runs the named checks, or all, and prints PASS or FAIL for each. They write no evidence."""
    failed = 0
    for check in checks:
        if wanted and check.__name__ not in wanted:
            continue
        try:
            print(f"PASS {check.__name__}  {check() or ''}", flush=True)
        except Exception as error:
            failed = 1
            d.shot(f"fail-{check.__name__}")
            subprocess.run([d.UI, "key", str(d.ESCAPE)])
            print(f"FAIL {check.__name__}  {type(error).__name__}: {error}", flush=True)
    raise SystemExit(failed)
