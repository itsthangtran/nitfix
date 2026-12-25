"""Windows, Dock, Spaces and Mission Control for verification scripts, on top of drive.py."""
import filecmp, pathlib, shutil, sys
from drive import *

DESK = str(HOME / "v/desk")
source = pathlib.Path(__file__).with_name("desk.swift")
if not (os.path.exists(DESK) and os.path.exists(DESK + ".swift") and filecmp.cmp(source, DESK + ".swift", False)):
    sh("swiftc", "-swift-version", "5", "-suppress-warnings", "-o", DESK, source, timeout=200)
    shutil.copy(source, DESK + ".swift")

TEXT, CALC = "com.apple.TextEdit", "com.apple.calculator"
W, Q, N, M, H, K = 13, 12, 45, 46, 4, 40
LEFT, RIGHT, DOWN, UP = 123, 124, 125, 126
CHORD = "cmd+ctrl+alt+k"


def desk(*args, **kw):
    return sh(DESK, *args, **kw)


def read(*args):
    return json.loads(desk(*args))


def keys(*steps):
    desk("keys", *steps)


def chord():
    """Presses the hotkey that `hotkey` gave an action."""
    keys("cmd+", "ctrl+", "alt+", K, "alt-", "ctrl-", "cmd-")


def front():
    return desk("front")


def in_front(bundle, seconds=6):
    until(f"{bundle} in front (it is {front()})", lambda: front() == bundle, seconds)


def app(bundle):
    return read("app", bundle)


def hidden(bundle):
    return app(bundle)["hidden"]


def runs(bundle):
    return app(bundle)["running"]


def ax(bundle):
    """Its windows by short title."""
    return {one["title"].removesuffix(".txt"): one for one in read("ax", bundle)}


def opened(bundle):
    return sorted(title for title, one in ax(bundle).items() if not one["minimized"])


def minimized(bundle):
    return sorted(title for title, one in ax(bundle).items() if one["minimized"])


def top():
    """Bundle and short title of the frontmost window."""
    first = read("windows")[0]
    return first["bundle"], first["title"].removesuffix(".txt")


def visible():
    return {one["bundle"] for one in read("windows")}


def center(frame):
    x, y, w, h = frame
    return x + w / 2, y + h / 2


def close(what, got, wanted, slack=3):
    expect(f"{what}: got {got}, wanted {wanted}", all(abs(a - b) <= slack for a, b in zip(got, wanted)))


def stays(what, look, seconds=1.2):
    """`look` has to stay true for a while."""
    end = time.time() + seconds
    while time.time() < end:
        expect(what, look())
        time.sleep(0.1)


def stop(*bundles):
    for bundle in bundles:
        state = app(bundle)
        if state["running"]:
            subprocess.run(["kill", "-9", str(state["pid"])])
    until("the apps to end", lambda: not any(runs(bundle) for bundle in bundles))


PLACES = {"doc1": (30, 60, 380, 260), "doc2": (440, 60, 380, 260), "doc3": (230, 350, 380, 240)}


def docs(count=1, place=True):
    """TextEdit with that many saved, untouched documents."""
    stop(TEXT)
    # Unsaved text of an earlier case would come back.
    for left in ("Library/Autosave Information", "Library/Saved Application State"):
        shutil.rmtree(HOME / "Library/Containers/com.apple.TextEdit/Data" / left, ignore_errors=True)
    folder = HOME / "v/docs"
    folder.mkdir(parents=True, exist_ok=True)
    names = [f"doc{number}" for number in range(1, count + 1)]
    for name in names:
        write(folder / f"{name}.txt", f"{name}\n" + "line\n" * 60)
    sh("open", "-a", "TextEdit", *[folder / f"{name}.txt" for name in names], "--args", "-ApplePersistenceIgnoreState", "YES")
    until("the documents", lambda: opened(TEXT) == names, 20)
    if place:
        for name in names:
            desk("place", TEXT, name, *PLACES[name])
    in_front(TEXT)
    time.sleep(0.6)
    return names


def calculator():
    stop(CALC)
    sh("open", "-a", "Calculator")
    until("Calculator", lambda: opened(CALC), 20)
    desk("place", CALC, "", 640, 330, 230, 400)
    in_front(CALC)
    time.sleep(0.6)


def sample(folder, version="1", name="Sample", menu_bar=False):
    """A real app with one window, without a Dock icon if `menu_bar`."""
    bundle = pathlib.Path(folder) / f"{name}.app"
    subprocess.run(["pkill", "-9", "-x", name], check=False)
    (bundle / "Contents/MacOS").mkdir(parents=True)
    write(bundle / "Contents/Info.plist", plistlib.dumps({
        "CFBundleIdentifier": f"test.{name.lower()}", "CFBundleExecutable": name, "CFBundleName": name,
        "CFBundlePackageType": "APPL", "CFBundleShortVersionString": version, "LSUIElement": menu_bar,
    }))
    shutil.copy(DESK, bundle / f"Contents/MacOS/{name}")
    sh("codesign", "--force", "--sign", "-", bundle)
    return bundle


def activate(bundle):
    desk("activate", bundle)
    in_front(bundle)
    time.sleep(0.4)


def light(title, name, mods="none", button="left", bundle=TEXT):
    """Clicks a traffic light."""
    x, y = read("button", bundle, title, name)
    desk("click", button, x, y, mods)


def tile(title):
    found = [one for one in read("dock") if one["title"] == title]
    expect(f"{title} is not in the Dock", found)
    return found[0]


def click_tile(title, button="left", mods="none", hold=70):
    desk("click", button, *center(tile(title)["frame"]), mods, hold)


def enter_mission():
    if read("mission"):
        leave_mission()
    desk("move", 500, 340)
    desk("notify", "com.apple.expose.awake")
    until("Mission Control", lambda: read("mission")["windows"] is not None, 5)
    time.sleep(1.2)


def leave_mission():
    if read("mission"):
        desk("notify", "com.apple.expose.awake")
        until("Mission Control to close", lambda: read("mission") is None, 5)
        time.sleep(0.6)


def in_mission(title):
    """The window with this short title. Mission Control may only know ids."""
    known = {one["id"]: one["title"] for one in read("windows")}
    for one in (read("mission") or {}).get("windows", []):
        if (one["title"] or known.get(one["id"], "")).removesuffix(".txt").startswith(title):
            return one
    return None


def hover(title):
    x, y = center(until(f"{title} in Mission Control", lambda: in_mission(title))["frame"])
    desk("move", x, y)
    time.sleep(0.4)


def spaces():
    return read("spaces")


def add_space():
    enter_mission()
    desk("newspace")
    until("another Space", lambda: len(spaces()["all"]) > 1)
    time.sleep(0.5)
    leave_mission()


def hotkey(slug, press=True):
    """Turns an action on with the test hotkey, as Settings does, and presses it."""
    ctl("enable", slug)
    ctl("hotkey", slug, CHORD)
    step(f"set the hotkey {CHORD} for {slug}")
    if press:
        chord()
        step("press it")


def hotkey_off(slug):
    ctl("disable", slug)
    ctl("hotkey", slug, "none")
    step("remove the hotkey and turn the action off")


def off(slug):
    ctl("disable", slug)
    step(f"turn {slug} off")
    time.sleep(0.4)


def run_desk(cases, artifact, cleanup):
    """`run_cases` that leaves Mission Control and clears hotkeys and options after each case."""
    def tidy(slug, case):
        def run(slug):
            stop(TEXT, CALC)
            desk("close", FINDER)
            time.sleep(0.5)
            try:
                return case(slug)
            finally:
                for action in (lambda: ctl("hotkey", slug, "none", check=False), lambda: ctl("set", slug, "{}", check=False), leave_mission):
                    try:
                        action()
                    except Exception as error:
                        print(f"  cleanup: {error}")
        return run
    commit = pathlib.Path(__file__).resolve().parents[1] / "bundle-commit"
    print("bundle", commit.read_text().strip() if commit.exists() else "unknown", flush=True)
    # Settings opens on the first launch and would lie among the test windows.
    sh("pkill", "-x", "nitfix", check=False)
    until("the app to end", lambda: subprocess.run(["pgrep", "-xq", "nitfix"]).returncode)
    write(HOME / "Library/Application Support/Nitfix/launched")
    try:
        run_cases({slug: tidy(slug, case) for slug, case in cases.items()}, artifact)
    finally:
        try:
            cleanup()
        except Failed as error:
            print(f"  cleanup: {error}")
