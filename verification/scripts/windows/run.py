"""Command+Q, the Dock and the window buttons: guest.sh windows/run.py [slug...]"""
from desk import *


def guard_q(slug):
    docs(1); keys("cmd+", Q, "cmd-"); until("before, Command+Q quits", lambda: not runs(TEXT))
    docs(1); enable(slug); keys("cmd+", Q, "cmd-"); step("press Command+Q once"); stays("once is ignored", lambda: runs(TEXT))
    keys("cmd+", Q, "wait120", Q, "cmd-"); step("press Q twice while holding Command"); until("twice quits", lambda: not runs(TEXT))
    docs(1); keys("cmd+", "shift+", Q, "shift-", "cmd-"); step("press Shift+Command+Q"); until("Shift quits", lambda: not runs(TEXT))
    docs(1); layers = len(read("layers")); keys("cmd+", f"{Q}+", "wait400"); step("hold Command+Q")
    expect("the timer shows", len(read("layers")) > layers); shot(slug)
    time.sleep(1); keys(f"{Q}-", "cmd-"); until("the hold quits", lambda: not runs(TEXT))
    def usual():
        docs(1); keys("cmd+", Q, "cmd-"); until("one press quits at once", lambda: not runs(TEXT))
    ways_out(slug, usual)
    return "One Command+Q was ignored; twice, with Shift, or held with a timer it quit. Once off, and after a quit or crash of Nitfix, one press quit at once"


def dock_click(slug):
    calculator(); docs(3); click_tile("TextEdit")
    stays("before, a click on the active app does nothing", lambda: not hidden(TEXT))
    enable(slug); time.sleep(0.6); click_tile("TextEdit"); step("click the tile of the active TextEdit")
    until("it hides", lambda: hidden(TEXT)); time.sleep(0.6)
    click_tile("TextEdit"); step("click it again")
    in_front(TEXT); until("it is back", lambda: not hidden(TEXT), 2); same("with all windows", len(opened(TEXT)), 3); time.sleep(0.6)
    click_tile("TextEdit", hold=1200); until("a long press opens the Dock's menu", lambda: tile("TextEdit")["menu"], 3); step("hold the button: the Dock's own menu opens")
    shot(slug); expect("a long press does not hide", not hidden(TEXT)); keys(ESCAPE); time.sleep(0.6)
    order = [one["title"] for one in read("dock")]
    x, y = center(tile("TextEdit")["frame"]); desk("drag", x, y, x + (130 if x < 400 else -130), y); time.sleep(1.2); step("drag the tile sideways")
    expect("dragging still moves the tile", [one["title"] for one in read("dock")] != order)
    def usual():
        activate(TEXT); click_tile("TextEdit"); stays("a click hides nothing", lambda: not hidden(TEXT))
    ways_out(slug, usual)
    return "A click hid TextEdit and the next one brought it back; a long press and a drag stayed with the Dock; before, once off, and after a quit or crash of Nitfix a click did nothing"


def unminimize_on_activate(slug):
    def start():
        docs(3); activate(FINDER)
        for name in ("doc1", "doc2", "doc3"): desk("minimize", TEXT, name, 1)
        until("three minimized", lambda: len(minimized(TEXT)) == 3); time.sleep(0.8)
    start(); desk("activate", TEXT)
    stays("before, activating restores nothing", lambda: len(minimized(TEXT)) == 3)
    enable(slug); start(); desk("activate", TEXT); step("minimize three windows and activate TextEdit")
    until("all three back", lambda: len(opened(TEXT)) == 3); shot(slug)
    activate(FINDER); desk("minimize", TEXT, "doc1", 1); time.sleep(0.8); desk("activate", TEXT); step("minimize only doc1 and activate TextEdit")
    stays("a single minimized window stays", lambda: minimized(TEXT) == ["doc1"], 1.5)
    for bundle, title in just_launched(2):
        desk("minimize", bundle, title, 1); until("minimized", lambda: minimized(bundle)); activate(FINDER); desk("activate", bundle)
        until(f"the window of the just launched {bundle} returns", lambda: opened(bundle), 4)
    step("kill TextEdit and a test app, open them again, minimize their only window at once and activate them, twice each")
    apart(slug)
    finder_stays(slug)
    def usual():
        start(); desk("activate", TEXT); stays("nothing is restored", lambda: len(minimized(TEXT)) == 3)
    ways_out(slug, usual)
    return "Activating TextEdit restored all three, but not a single minimized one next to open windows; nothing before, once off, and after a quit or crash of Nitfix. Next to a fullscreen window and from another Space nothing was restored. Finder stayed minimized when it came forward because Calculator quit or hid, and was restored when activated. It also worked right after each of two relaunches of two apps"


def apart(slug):
    """Windows in fullscreen and on other Spaces."""
    docs(2); keys("cmd+", "ctrl+", 3, "ctrl-", "cmd-"); full = until("fullscreen", lambda: [title for title, one in ax(TEXT).items() if one["full"]])[0]; time.sleep(1.5)
    other = "doc1" if full == "doc2" else "doc2"
    keys("ctrl+", LEFT, "ctrl-"); time.sleep(1.5); activate(FINDER); time.sleep(1)
    desk("minimize", TEXT, other, 1); time.sleep(1.2); step(f"{full} is in fullscreen; minimize {other} and activate TextEdit"); desk("activate", TEXT)
    stays("the minimized window stays next to a fullscreen one", lambda: other in minimized(TEXT) or other not in ax(TEXT), 2)
    stop(TEXT); time.sleep(1.5)
    one_space(); add_space(); keys("ctrl+", RIGHT, "ctrl-"); until("Space 2", lambda: spaces()["current"] == spaces()["all"][1]); time.sleep(1.2)
    docs(1); desk("minimize", TEXT, "doc1", 1); until("minimized", lambda: minimized(TEXT) == ["doc1"]); time.sleep(0.8)
    keys("ctrl+", LEFT, "ctrl-"); until("Space 1", lambda: spaces()["current"] == spaces()["all"][0]); time.sleep(1.2)
    activate(FINDER); desk("activate", TEXT); step("minimize a window on Space 2 and activate TextEdit on Space 1")
    time.sleep(2)
    expect("the window of Space 2 stays minimized", not opened(TEXT)); stop(TEXT); one_space()


def finder_stays(slug):
    stop(TEXT, CALC); sh("open", HOME); in_front(FINDER); time.sleep(0.8); name = next(iter(ax(FINDER)))
    for what, press in (("quits", Q), ("hides", H)):
        desk("minimize", FINDER, name, 1); until("Finder minimized", lambda: minimized(FINDER) == [name]); calculator()
        keys("cmd+", press, "cmd-"); step(f"minimize Finder's window; Calculator {what}"); in_front(FINDER)
        stays(f"Finder stays minimized when Calculator {what}", lambda: minimized(FINDER) == [name], 2)
    calculator(); activate(FINDER); step("activate Finder from Calculator")
    until("Finder's window returns", lambda: opened(FINDER) == [name]); stop(CALC)


def just_launched(turns):
    """Kills TextEdit and a test app and opens them again, each time yielding as soon as the window shows."""
    folder = HOME / "v"; shutil.rmtree(folder / "Sample.app", ignore_errors=True); app_path = sample(folder)
    for turn in range(turns):
        for bundle, title, start in ((TEXT, "doc1", lambda: docs(1, settle=False)), ("test.sample", "Test", lambda: sh("open", app_path))):
            stop(bundle); start(); until("its window", lambda: opened(bundle))
            yield bundle, title
            stop(bundle)


def quit_last(slug):
    docs(2); enable(slug); light("doc1", "Close"); step("close the first of two windows")
    until("one window left", lambda: opened(TEXT) == ["doc2"])
    stays("TextEdit keeps running", lambda: runs(TEXT), 2)
    light("doc2", "Close"); step("close the last one")
    until("TextEdit quits", lambda: not runs(TEXT)); shot(slug)
    docs(2); light("doc1", "Close"); until("doc2 alone", lambda: opened(TEXT) == ["doc2"])
    desk("alert"); time.sleep(1.5); shot(slug + "-alert"); light("doc2", "Close"); step("close the last window while its button lies in the clear margin of a system alert")
    until("TextEdit quits beside an alert", lambda: not runs(TEXT)); clear_alerts()
    docs(1); keys("cmd+", W, "cmd-"); step("close the last window with Command+W")
    until("Command+W quits too", lambda: not runs(TEXT))
    enable(slug, {"excluded-apps": [TEXT]}); docs(1); light("doc1", "Close"); step("exclude TextEdit")
    stays("an excluded app stays", lambda: runs(TEXT), 2.5)
    ctl("set", slug, "{}"); time.sleep(0.4); docs(1); keys("cmd+", "ctrl+", 3, "ctrl-", "cmd-"); until("fullscreen", lambda: ax(TEXT)["doc1"]["full"]); time.sleep(1.5)
    desk("move", 512, 0); time.sleep(1.2); light("doc1", "Close"); step("click the red button of a fullscreen window")
    until("the fullscreen window closes", lambda: not opened(TEXT)); stays("TextEdit keeps running", lambda: runs(TEXT), 3); time.sleep(1)
    shutil.rmtree(HOME / "v/Tray.app", ignore_errors=True); tray = sample(HOME / "v", name="Tray", menu_bar=True)
    for close in (lambda: light("Test", "Close", bundle="test.tray"), lambda: keys("cmd+", W, "cmd-")):
        sh("open", tray); until("its window", lambda: opened("test.tray")); time.sleep(0.8); close(); step("close the only window of a menu bar app")
        until("the window closes", lambda: not opened("test.tray")); stays("the menu bar app stays", lambda: runs("test.tray"), 3); stop("test.tray")
    sample_app = HOME / "v/Sample.app"; shutil.rmtree(sample_app, ignore_errors=True); sample(HOME / "v"); sh("open", sample_app)
    until("its window", lambda: opened("test.sample")); time.sleep(0.8); light("Test", "Close", bundle="test.sample"); step("close the same window in an app with a Dock icon")
    until("the app with a Dock icon quits", lambda: not runs("test.sample"))
    ctl("set", slug, "{}"); time.sleep(0.4)
    for close in (lambda bundle, title: light(title, "Close", bundle=bundle), lambda bundle, title: (in_front(bundle), keys("cmd+", W, "cmd-"))):
        for bundle, title in just_launched(2):
            close(bundle, title); until(f"the just launched {bundle} quits", lambda: not runs(bundle), 6)
    step("kill TextEdit and a test app, open them again and close their window at once, twice by button and twice with Command+W")
    def usual():
        docs(1); light("doc1", "Close"); until("the window closes", lambda: not opened(TEXT)); stays("TextEdit stays", lambda: runs(TEXT), 2.5)
    ways_out(slug, usual)
    return "Closing the last window by button, also close to a system alert, or by Command+W quit TextEdit; excluded, once off, and after a quit or crash of Nitfix it kept running. The red button of a fullscreen window and closing the only window of a menu bar app did not quit; the same app with a Dock icon did, and so did both apps right after each of four relaunches"


def green(slug):
    docs(1); before = ax(TEXT)["doc1"]["frame"]
    enable(slug); light("doc1", "Zoom"); step("click the green button")
    until("the window fills the screen", lambda: ax(TEXT)["doc1"]["frame"][2] > 1000)
    filled = ax(TEXT)["doc1"]; expect("not in fullscreen", not filled["full"]); shot(slug)
    desk("move", 500, 400); time.sleep(0.5); light("doc1", "Zoom"); step("click it again")
    until("the old size returns", lambda: ax(TEXT)["doc1"]["frame"][2] < 500)
    close("old frame", ax(TEXT)["doc1"]["frame"], before)
    desk("move", 500, 400); time.sleep(0.5); light("doc1", "Zoom", "alt"); step("Option+click it")
    until("Option enters fullscreen", lambda: ax(TEXT)["doc1"]["full"]); time.sleep(1.5)
    keys("cmd+", "ctrl+", 3, "ctrl-", "cmd-")
    until("out of fullscreen", lambda: not ax(TEXT)["doc1"]["full"]); time.sleep(1.5)
    def usual():
        desk("move", 500, 400); time.sleep(0.5); light("doc1", "Zoom")
        until("the button enters fullscreen", lambda: ax(TEXT)["doc1"]["full"]); time.sleep(1.5)
        keys("cmd+", "ctrl+", 3, "ctrl-", "cmd-"); until("out of fullscreen", lambda: not ax(TEXT)["doc1"]["full"]); time.sleep(1.5)
    ways_out(slug, usual)
    return f"The window went from {before} to {filled['frame']} and back; Option+click entered fullscreen, and so did a plain click once off and after a quit or crash of Nitfix"


run_desk({"guard-command-q": guard_q, "dock-click-active-app": dock_click, "unminimize-on-activate": unminimize_on_activate,
          "quit-on-last-window": quit_last, "green-button-fill": green},
         "windows/run.py", lambda: (stop(TEXT, CALC), one_space(), desk("move", 500, 300)))
