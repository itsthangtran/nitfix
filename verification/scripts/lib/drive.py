"""Shared helpers for verification scripts. Runs inside the VM, started by lib/guest.sh."""
import json, os, pathlib, plistlib, shutil, subprocess, sys, time, traceback

HOME = pathlib.Path.home()
UI = str(HOME / "v/ui")
CTL = "/Applications/Nitfix.app/Contents/MacOS/nitfixctl"
RUNS = pathlib.Path(os.environ["OUT"])
FINDER = "com.apple.finder"
ALERTS = "UserNotificationCenter"
RETURN, ESCAPE = 36, 53


class Failed(Exception):
    pass


def sh(*args, check=True, input=None, timeout=60):
    done = subprocess.run([str(a) for a in args], capture_output=True, text=True, input=input, timeout=timeout)
    if check and done.returncode:
        raise Failed(f"{pathlib.Path(str(args[0])).name} {' '.join(map(str, args[1:]))[:200]}: {(done.stderr or done.stdout).strip()[:600]}")
    return done.stdout.rstrip("\n")


def ui(*args, **kw):
    return sh(UI, *args, **kw)


def ctl(*args, **kw):
    return sh(CTL, *args, **kw)


def script(text, *args, timeout=60):
    return sh("osascript", "-", *args, input=text, timeout=timeout)


def until(what, look, seconds=8):
    """Polls until `look` returns something true, and returns it."""
    end = time.time() + seconds
    problem = None
    while True:
        try:
            found = look()
            if found:
                return found
        except (Failed, OSError, LookupError, TypeError) as error:
            problem = error
        if time.time() > end:
            raise Failed(f"timed out: {what}" + (f" ({problem})" if problem else ""))
        time.sleep(0.1)


def same(what, got, wanted):
    if got != wanted:
        raise Failed(f"{what}: got {got!r}, wanted {wanted!r}")
    return got


def expect(what, truth):
    if not truth:
        raise Failed(what)


def clipboard():
    return subprocess.run(["pbpaste"], capture_output=True, env={**os.environ, "LANG": "en_US.UTF-8"}).stdout.decode()


def set_clipboard(text):
    subprocess.run(["pbcopy"], input=text.encode(), env={**os.environ, "LANG": "en_US.UTF-8"}, check=True)


# Finder -----------------------------------------------------------------------------------------

AS_FILES = 'on run argv\nset targets to {}\nrepeat with one in rest of argv\nset end of targets to (POSIX file (contents of one)) as alias\nend repeat\n'


def show(folder):
    """One Finder window on `folder`, in list view, at a known place."""
    script(
        "on run argv\n"
        'tell application "Finder"\nactivate\nclose every Finder window\n'
        "set w to make new Finder window to ((POSIX file (item 1 of argv)) as alias)\n"
        "set current view of w to list view\nset bounds of w to {40, 60, 760, 460}\nend tell\nend run",
        folder,
    )
    until("Finder in front", lambda: ui("front") == FINDER)
    time.sleep(0.4)


def tree(depth=14):
    return ui("dump", FINDER, depth)


def rect(line):
    place, size = line.split("[", 1)[1].split("]")[0].split(" ")
    (x, y), (w, h) = map(int, place.split(",")), map(int, size.split("x"))
    return x, y, w, h


def row_of(name):
    """Center of the list row that shows this file name."""
    lines = [line for line in tree().splitlines() if "AXMenu" not in line]
    # Finder hides the extension of an app.
    shown = {name, name.removesuffix(".app")}
    quoted = [f"value={json.dumps(one, ensure_ascii=False)}" for one in shown]
    for line in lines:
        if line.strip().startswith(("AXTextField", "AXStaticText")) and any(one in line for one in quoted) and "[" in line:
            x, y, w, h = rect(line)
            if x > 200 and w > 0:
                return x + min(w // 2, 25), y + h // 2
    raise Failed(f"{name} is not visible in Finder")


def select(*paths):
    script(
        "on run argv\nset targets to {}\nrepeat with one in argv\nset end of targets to (POSIX file (contents of one))\nend repeat\n"
        'tell application "Finder"\nset picked to {}\nrepeat with one in targets\nset end of picked to item (one as text)\nend repeat\n'
        "set selection to picked\nend tell\nend run",
        *paths,
    )
    time.sleep(0.3)


def selection():
    text = script(
        'tell application "Finder"\nset out to ""\nrepeat with one in (get selection)\nset out to out & (URL of one) & linefeed\nend repeat\nend tell\nreturn out'
    )
    from urllib.parse import unquote, urlparse

    return sorted(unquote(urlparse(line).path).rstrip("/") for line in text.splitlines() if line)


def spot(paths):
    """Shows the folder, selects the items and returns where to right click."""
    paths = [pathlib.Path(p) for p in paths]
    show(paths[0].parent)
    until(f"{paths[0].name} in the list", lambda: row_of(paths[0].name))
    if len(paths) > 1:
        select(*paths)
        same("Finder selection", selection(), sorted(map(str, paths)))
    return row_of(paths[0].name)


EMPTY = (500, 375)


def finder_menu(paths=(), container=None):
    """The rows Finder really shows for a right click."""
    x, y = spot(paths) if paths else (show(container), EMPTY)[1]
    return json.loads(ui("context", FINDER, x, y))


def titles(rows):
    return [row["title"] for row in rows]


def tray(*titles):
    """Clicks the Nitfix icon and, with titles, a row. The icon sometimes misses a click, so click again and say so."""
    for left in (2, 1, 0):
        try:
            return ui("tray", "Nitfix", *titles)
        except Failed as error:
            if "did not open" not in str(error) or not left:
                raise
            print("  note: a click on the menu bar icon opened no menu; clicking again", flush=True)
            time.sleep(0.5)


# Alerts -----------------------------------------------------------------------------------------


def alert(seconds=8):
    """The labels of the open alert."""
    labels = until("an alert", lambda: json.loads(ui("texts", ALERTS)), seconds)
    time.sleep(0.6)  # it still grows into place
    return labels


def no_alert(seconds=1.0):
    end = time.time() + seconds
    while time.time() < end:
        done = subprocess.run([UI, "texts", ALERTS], capture_output=True, text=True)
        if done.returncode == 0 and json.loads(done.stdout):
            raise Failed(f"unexpected alert: {done.stdout.strip()}")
        time.sleep(0.2)


def answer(button):
    closed = lambda: subprocess.run([UI, "texts", ALERTS], capture_output=True, text=True).stdout.strip() in ("", "[]")
    # The alert still grows into place when its text can already be read.
    time.sleep(0.6)
    for _ in range(3):
        ui("press", ALERTS, button, "AXButton")
        for _ in range(8):
            time.sleep(0.25)
            if closed():
                return
    shot("alert-stuck")
    raise Failed(f"{button} did not close the alert: {ui('texts', ALERTS, check=False)}")


def clear_alerts():
    for _ in range(5):
        done = subprocess.run([UI, "texts", ALERTS], capture_output=True, text=True)
        if done.returncode or done.stdout.strip() in ("", "[]"):
            return
        for button in ("Cancel", "OK"):
            if json.dumps(button) in done.stdout:
                subprocess.run([UI, "press", ALERTS, button, "AXButton"], capture_output=True)
                break
        time.sleep(0.4)


def prepare():
    """Clears what would cover the targets: banners, password prompts, other windows."""
    for args in (["launchctl", "bootout", f"gui/{os.getuid()}/com.apple.notificationcenterui.agent"], ["killall", "SecurityAgent", "sfltool", "UserNotificationCenter"], ["killall", "System Settings", "Terminal", "TextEdit", "Calculator", "Calendar", "Notes", "Safari", "Mail", "App Store", "Shortcuts"]):
        subprocess.run(args, capture_output=True)
    # The first capture on a fresh VM makes macOS ask about the tool that takes it.
    sh("screencapture", "-x", "/tmp/first.png")
    # On a fresh VM the question takes a few seconds to appear.
    for _ in range(8):
        time.sleep(0.5)
        if '"Allow"' in subprocess.run([UI, "texts", ALERTS], capture_output=True, text=True).stdout:
            time.sleep(0.6)
            ui("press", ALERTS, "Allow")
            time.sleep(0.5)
            break


def start_app():
    # Opening it a second time shows Settings, in front of whatever a script works with.
    if not sh("pgrep", "-x", "nitfix", check=False):
        sh("open", "-g", "/Applications/Nitfix.app")
    until("the app to answer", lambda: ctl("ping"))


def shot(name):
    sh("screencapture", "-x", RUNS / f"{name}.png")


# Fixtures ---------------------------------------------------------------------------------------


def fresh(name):
    """An empty folder in Documents, away from the folders other features watch."""
    folder = HOME / "Documents/verify" / name
    if folder.exists():
        sh("chflags", "-R", "nouchg", folder)
        shutil.rmtree(folder)
    folder.mkdir(parents=True)
    return folder


def write(path, content=""):
    path = pathlib.Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(content if isinstance(content, bytes) else content.encode())
    return path


# Results ----------------------------------------------------------------------------------------

STEPS = []


def step(text):
    STEPS.append(text)


def states():
    return {state["id"]: state for state in json.loads(ctl("list", "--json"))}


def enable(slug, options=None):
    if options is not None:
        ctl("set", slug, json.dumps(options))
    ctl("enable", slug)
    problem = states()[slug].get("problem")
    if problem:
        raise Failed(f"{slug} is on but reports: {problem}")


def run_cases(cases, artifact):
    """`cases` maps a slug to a function that raises or returns what it observed."""
    only = set(sys.argv[1:])
    results = RUNS / "results"
    results.mkdir(exist_ok=True)
    failed = 0
    prepare()
    start_app()
    for slug, case in cases.items():
        if only and slug not in only:
            continue
        STEPS.clear()
        clear_alerts()
        started = time.time()
        try:
            observed = case(slug)
            expect("the case returned nothing", observed)
            result = {"slug": slug, "pass": True, "steps": list(STEPS), "observed": observed}
            print(f"PASS {slug}  {observed}", flush=True)
        except Exception as error:
            failed += 1
            result = {"slug": slug, "pass": False, "error": str(error)}
            detail = str(error) if isinstance(error, Failed) else traceback.format_exc()
            print(f"FAIL {slug}  {detail}", flush=True)
            shot(f"fail-{slug}")
            log = sh("bash", "-c", "log show --last 20s --style compact --predicate 'subsystem == \"io.github.itsthangtran.nitfix\"' | tail -n +2 | tail -8 | cut -c1-300", check=False)
            print(f"  log: {log or 'empty'}\n  enabled: {states()[slug]['enabled']}  now: {ctl('ping', check=False)}", flush=True)
            subprocess.run([UI, "key", str(ESCAPE)])
            clear_alerts()
        finally:
            subprocess.run([CTL, "disable", slug], capture_output=True)
        result |= {"seconds": round(time.time() - started, 1), "artifact": artifact, "macos": sh("sw_vers", "-productVersion")}
        results.mkdir(parents=True, exist_ok=True)  # moving the clock makes macOS clean /tmp
        (results / f"{slug}.json").write_text(json.dumps(result, ensure_ascii=False))
    sys.exit(1 if failed else 0)
