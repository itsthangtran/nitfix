"""Windows, the Dock and Spaces for verification scripts, on top of drive.py."""
import filecmp, pathlib, shutil, sys
from drive import *

DESK = str(HOME / "v/desk")
source = pathlib.Path(__file__).with_name("desk.swift")
if not (os.path.exists(DESK) and os.path.exists(DESK + ".swift") and filecmp.cmp(source, DESK + ".swift", False)):
    sh("swiftc", "-swift-version", "5", "-suppress-warnings", "-o", DESK, source, timeout=200)
    shutil.copy(source, DESK + ".swift")

APP = "io.github.itsthangtran.nitfix"
TEXT, CALC = "com.apple.TextEdit", "com.apple.calculator"
W, Q, H = 13, 12, 4
LEFT, RIGHT = 123, 124


def desk(*args, **kw):
    return sh(DESK, *args, **kw)


def read(*args):
    return json.loads(desk(*args))


def keys(*steps):
    desk("keys", *steps)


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


def docs(count=1, settle=True):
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
    if not settle:
        return names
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


def sample(folder, name="Sample", menu_bar=False):
    """A real app with one window, without a Dock icon if `menu_bar`."""
    bundle = pathlib.Path(folder) / f"{name}.app"
    subprocess.run(["pkill", "-9", "-x", name], check=False)
    (bundle / "Contents/MacOS").mkdir(parents=True)
    write(bundle / "Contents/Info.plist", plistlib.dumps({
        "CFBundleIdentifier": f"test.{name.lower()}", "CFBundleExecutable": name, "CFBundleName": name,
        "CFBundlePackageType": "APPL", "LSUIElement": menu_bar,
    }))
    shutil.copy(DESK, bundle / f"Contents/MacOS/{name}")
    sh("codesign", "--force", "--sign", "-", bundle)
    return bundle


def activate(bundle):
    desk("activate", bundle)
    in_front(bundle)
    time.sleep(0.4)


def light(title, name, mods="none", bundle=TEXT):
    """Clicks a traffic light."""
    x, y = read("button", bundle, title, name)
    desk("click", x, y, mods)


def tile(title):
    found = [one for one in read("dock") if one["title"] == title]
    expect(f"{title} is not in the Dock", found)
    return found[0]


def click_tile(title, hold=70):
    desk("click", *center(tile(title)["frame"]), "none", hold)


def enter_mission():
    if read("mission"):
        leave_mission()
    desk("move", 500, 340)
    desk("notify", "com.apple.expose.awake")
    until("Mission Control", lambda: read("mission"), 5)
    time.sleep(1.2)


def leave_mission():
    if read("mission"):
        desk("notify", "com.apple.expose.awake")
        until("Mission Control to close", lambda: not read("mission"), 5)
        time.sleep(0.6)


def spaces():
    return read("spaces")


def add_space():
    enter_mission()
    desk("newspace")
    until("another Space", lambda: len(spaces()["all"]) > 1)
    time.sleep(0.5)
    leave_mission()


def one_space():
    """Removes the Spaces a case added, through macOS itself."""
    while len(spaces()["all"]) > 1:
        before = len(spaces()["all"])
        enter_mission()
        desk("dropspace")
        until("a Space to go", lambda: len(spaces()["all"]) < before)
        leave_mission()


def off(slug):
    ctl("disable", slug)
    step(f"turn {slug} off")
    time.sleep(0.4)


def ended():
    return subprocess.run(["pgrep", "-xq", "nitfix"]).returncode


def ways_out(slug, check):
    """`check` proves that macOS behaves as usual. It has to pass once the feature is off, and after Nitfix quit or crashed with it on."""
    off(slug)
    check()
    for how, end in (("quit", lambda: ui("tray", APP, "Quit Nitfix")), ("kill -9", lambda: sh("pkill", "-9", "-x", "nitfix"))):
        enable(slug)
        end()
        until(f"Nitfix to end after {how}", ended)
        step(f"turn it on and end Nitfix: {how}")
        try:
            check()
        finally:
            start_app()


def run_desk(cases, artifact, cleanup):
    """`run_cases` that leaves Mission Control and clears the options after each case."""
    def tidy(slug, case):
        def run(slug):
            stop(TEXT, CALC)
            desk("close", FINDER)
            time.sleep(0.5)
            try:
                return case(slug)
            finally:
                for action in (lambda: ctl("set", slug, "{}", check=False), leave_mission):
                    try:
                        action()
                    except Exception as error:
                        print(f"  cleanup: {error}")
        return run
    # Without a saved choice the welcome window opens and would lie among the test windows.
    sh("pkill", "-x", "nitfix", check=False)
    until("the app to end", ended)
    write(HOME / "Library/Application Support/Nitfix/settings.json", '{"features": {"keep-awake": {"enabled": false}}}')
    try:
        run_cases({slug: tidy(slug, case) for slug, case in cases.items()}, artifact)
    finally:
        try:
            cleanup()
        except Failed as error:
            print(f"  cleanup: {error}")
