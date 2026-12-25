"""Windows group: guest.sh windows/run.py [slug...]"""
from desk import *


def focus_on_scroll(slug):
    docs(1); calculator()
    x, y = 200, 200
    desk("scroll", x, y); step("scroll over TextEdit behind Calculator")
    stays("before, Calculator stays in front", lambda: front() == CALC)
    enable(slug)
    desk("scroll", x, y, "alt")
    stays("a scroll with Option changes nothing", lambda: front() == CALC)
    desk("scroll", x, y); step("turn it on and scroll again")
    in_front(TEXT, 3)
    until("doc1 is the front window", lambda: top() == (TEXT, "doc1"), 2)
    off(slug); activate(CALC)
    desk("scroll", x, y)
    stays("once off, Calculator stays in front", lambda: front() == CALC)
    return "Scrolling over TextEdit brought it in front of Calculator; with Option held or once off it stayed behind"


def mission(slug, code, done, seen):
    docs(3)
    enter_mission(); hover("doc1"); keys("cmd+", code, "cmd-")
    stays("before, the key does nothing", lambda: not done())
    leave_mission(); activate(TEXT)
    enable(slug)
    enter_mission(); hover("doc1"); step("open Mission Control and hover doc1")
    keys("cmd+", code, "cmd-"); step("press the shortcut")
    until(seen, done)
    expect("Mission Control stays open", read("mission"))
    shot(slug)
    leave_mission(); off(slug)
    docs(3); enter_mission(); hover("doc1"); keys("cmd+", code, "cmd-")
    stays("once off, the key does nothing", lambda: not done())
    leave_mission()
    return seen + " while Mission Control stayed open; nothing happened before and once off"


def mission_close(slug):
    seen = mission(slug, W, lambda: opened(TEXT) == ["doc2", "doc3"], "Command+W closed only the hovered doc1")
    docs(3); enable(slug)
    enter_mission(); x, y = center(in_mission("doc2")["frame"])
    desk("click", "right", x, y); step("right click doc2")
    until("right click closes", lambda: opened(TEXT) == ["doc1", "doc3"])
    expect("Mission Control stays open", read("mission"))
    leave_mission()
    enable(slug, {"middle-click": "minimize"}); time.sleep(0.4)
    enter_mission(); x, y = center(in_mission("doc1")["frame"])
    desk("click", "middle", x, y); step("set middle-click to minimize and middle click doc1")
    until("middle click minimizes", lambda: minimized(TEXT) == ["doc1"])
    leave_mission(); docs(2)
    ctl("set", slug, json.dumps({"right-click": "hide", "middle-click": "quit"})); time.sleep(0.4)
    for button, what, done in (("right", "hide", lambda: hidden(TEXT)), ("middle", "quit", lambda: not runs(TEXT))):
        activate(TEXT); enter_mission(); x, y = center(until("doc1", lambda: in_mission("doc1"))["frame"])
        desk("click", button, x, y); step(f"set {button}-click to {what} and {button} click doc1")
        until(f"{button} click: {what}", done); expect("Mission Control stays open", read("mission")); leave_mission()
    ctl("set", slug, "{}")
    return seen + ". Right click closed doc2. Set to minimize, hide and quit, clicks did that too"


def mission_minimize(slug):
    return mission(slug, M, lambda: minimized(TEXT) == ["doc1"], "Command+M minimized only the hovered doc1")


def mission_quit(slug):
    return mission(slug, Q, lambda: not runs(TEXT), "Command+Q quit TextEdit")


def mission_hide(slug):
    return mission(slug, H, lambda: hidden(TEXT), "Command+H hid TextEdit")


def mission_arrows(slug):
    docs(3); enable(slug); enter_mission()
    one, two = in_mission("doc1")["frame"], in_mission("doc2")["frame"]
    hover("doc1")
    keys(RIGHT if two[0] > one[0] + 30 else LEFT if two[0] < one[0] - 30 else DOWN); step("hover doc1 and press the arrow toward doc2")
    until("the pointer reaches another window", lambda: not inside(read("pointer"), one), 3)
    at = read("pointer")
    titles = {title: in_mission(title)["frame"] for title in ("doc2", "doc3") if in_mission(title)}
    found = [title for title, frame in titles.items() if inside(at, frame)]
    expect(f"the pointer is over a window ({at}, {titles})", found)
    time.sleep(0.4); shot(slug)
    keys(RETURN); step("press Return")
    until("Mission Control to close", lambda: read("mission") is None, 5)
    until("the window in front", lambda: top() == (TEXT, found[0]), 4)
    off(slug); enter_mission(); hover("doc1"); before = read("pointer")
    keys(RIGHT); time.sleep(0.6)
    same("once off, the arrow does not move the highlight", read("pointer"), before)
    leave_mission()
    return f"The arrow highlighted {found[0]} and Return brought it forward and closed Mission Control; once off the arrow did nothing"


def inside(at, frame):
    x, y, w, h = frame
    return x <= at[0] <= x + w and y <= at[1] <= y + h


def one_space():
    """Removes the Spaces a test added, through macOS itself."""
    while len(spaces()["all"]) > 1:
        enable("mission-control-close-space")
        before = len(spaces()["all"])
        enter_mission(); right_click_space(-1)
        until("a Space to go", lambda: len(spaces()["all"]) < before)
        leave_mission(); ctl("disable", "mission-control-close-space")


def right_click_space(index):
    desk("move", 512, 12); time.sleep(1.2)
    shown = [one for one in read("mission")["spaces"] if one["id"] == "mc.spaces.list"]
    print("  spaces:", shown, flush=True); shot("spaces")
    # macOS reports the center of a thumbnail as its origin.
    desk("click", "right", *shown[index]["frame"][:2])


def close_space(slug):
    one_space(); add_space(); before = spaces()["all"]
    enter_mission(); right_click_space(-1)
    stays("before, a right click removes nothing", lambda: spaces()["all"] == before)
    leave_mission(); enable(slug)
    enter_mission(); right_click_space(-1); step("add a Space, open Mission Control and right click its thumbnail")
    until("the Space to go", lambda: spaces()["all"] == before[:-1])
    expect("Mission Control stays open", read("mission"))
    right_click_space(0); step("right click the last Space")
    stays("the last Space stays", lambda: spaces()["all"] == before[:-1])
    leave_mission(); off(slug)
    return "A right click removed the added Space and left the last one; before turning it on it removed nothing"


def unminimize_on_activate(slug):
    def start():
        docs(3); activate(FINDER)
        for name in ("doc1", "doc2", "doc3"): desk("minimize", TEXT, name, 1)
        until("three minimized", lambda: len(minimized(TEXT)) == 3); time.sleep(0.8)
    start(); desk("activate", TEXT)
    stays("before, activating restores nothing", lambda: len(minimized(TEXT)) == 3)
    enable(slug); start(); desk("activate", TEXT); step("minimize three windows and activate TextEdit")
    until("all three back", lambda: len(opened(TEXT)) == 3)
    activate(FINDER); desk("minimize", TEXT, "doc1", 1); time.sleep(0.8); desk("activate", TEXT)
    stays("a single minimized window stays", lambda: minimized(TEXT) == ["doc1"], 1.5)
    enable(slug, {"mode": "all"}); activate(FINDER); desk("activate", TEXT); step("mode all")
    until("mode all restores it", lambda: len(opened(TEXT)) == 3)
    enable(slug, {"mode": "one-if-all-minimized"}); start(); desk("activate", TEXT); step("mode one-if-all-minimized")
    until("one window back", lambda: len(opened(TEXT)) == 1)
    stays("only one", lambda: len(opened(TEXT)) == 1)
    ctl("set", slug, "{}")
    apart(slug)
    finder_stays(slug)
    off(slug); start(); desk("activate", TEXT)
    stays("once off, nothing is restored", lambda: len(minimized(TEXT)) == 3)
    return "Activating TextEdit restored all three, only a missing one in mode all, or exactly one, as set; nothing before and once off. Next to a fullscreen window and from another Space nothing was restored. Finder stayed minimized when it came forward because Calculator quit or hid, and was restored when activated"


def apart(slug):
    """Windows in fullscreen and on other Spaces."""
    docs(2); keys("cmd+", "ctrl+", 3, "ctrl-", "cmd-"); full = until("fullscreen", lambda: [title for title, one in ax(TEXT).items() if one["full"]])[0]; time.sleep(1.5)
    other = "doc1" if full == "doc2" else "doc2"
    keys("ctrl+", LEFT, "ctrl-"); time.sleep(1.5); activate(FINDER); time.sleep(1)
    before = len(desk_ids(TEXT)); step(f"{full} is in fullscreen; minimize {other} and activate TextEdit")
    for title in minimizable(other): desk("minimize", TEXT, title, 1)
    time.sleep(1.2); desk("activate", TEXT)
    stays("the minimized window stays next to a fullscreen one", lambda: other in minimized(TEXT) or other not in ax(TEXT), 2)
    print("  fullscreen:", before, ax(TEXT), flush=True)
    stop(TEXT); time.sleep(1.5)
    one_space(); add_space(); keys("ctrl+", RIGHT, "ctrl-"); second = until("Space 2", lambda: spaces()["current"] == spaces()["all"][1]); time.sleep(1.2)
    docs(1); desk("minimize", TEXT, "doc1", 1); until("minimized", lambda: minimized(TEXT) == ["doc1"]); time.sleep(0.8)
    keys("ctrl+", LEFT, "ctrl-"); until("Space 1", lambda: spaces()["current"] == spaces()["all"][0]); time.sleep(1.2)
    activate(FINDER); desk("activate", TEXT); step("minimize a window on Space 2 and activate TextEdit on Space 1")
    time.sleep(2); print("  other Space:", spaces(), ax(TEXT), sorted(visible()), flush=True)
    expect("the window of Space 2 stays minimized", not opened(TEXT)); stop(TEXT); one_space()


def minimizable(title):
    return [one for one in ax(TEXT) if one == title]


def desk_ids(bundle):
    return [one["id"] for one in read("windows") if one["bundle"] == bundle]


def finder_stays(slug):
    stop(TEXT, CALC); sh("open", HOME); in_front(FINDER); time.sleep(0.8); name = next(iter(ax(FINDER)))
    for what, press in (("quits", Q), ("hides", H)):
        desk("minimize", FINDER, name, 1); until("Finder minimized", lambda: minimized(FINDER) == [name]); calculator()
        keys("cmd+", press, "cmd-"); step(f"minimize Finder's window; Calculator {what}"); in_front(FINDER)
        stays(f"Finder stays minimized when Calculator {what}", lambda: minimized(FINDER) == [name], 2)
    calculator(); activate(FINDER); step("activate Finder from Calculator")
    until("Finder's window returns", lambda: opened(FINDER) == [name]); stop(CALC)


def guard_w(slug):
    docs(2); keys("cmd+", W, "cmd-")
    until("before, Command+W closes", lambda: len(opened(TEXT)) == 1)
    docs(2); enable(slug, {"apps": [TEXT]}); step("guard TextEdit")
    keys("cmd+", W, "cmd-"); stays("one Command+W is ignored", lambda: len(opened(TEXT)) == 2)
    keys("cmd+", W, "wait120", W, "cmd-"); step("press W twice while holding Command")
    until("twice closes", lambda: len(opened(TEXT)) == 1)
    docs(2); keys("cmd+", "shift+", W, "shift-", "cmd-"); step("press Shift+Command+W")
    until("Shift+Command+W closes one", lambda: len(opened(TEXT)) == 1)
    docs(2); layers = len(read("layers"))
    keys("cmd+", f"{W}+", "wait400"); step("hold Command+W")
    expect("the timer shows", len(read("layers")) > layers); shot(slug)
    time.sleep(1.0); keys(f"{W}-", "cmd-")
    until("the hold closes", lambda: len(opened(TEXT)) == 1)
    sh("open", HOME); in_front(FINDER); time.sleep(0.8); count = len(read("ax", FINDER))
    keys("cmd+", W, "cmd-"); until("other apps close at once", lambda: len(read("ax", FINDER)) == count - 1)
    docs(2); off(slug); keys("cmd+", W, "cmd-")
    until("once off, Command+W closes", lambda: len(opened(TEXT)) == 1)
    return "One Command+W was ignored; twice, with Shift, or held with a timer it closed one window. Finder was not guarded. Once off it closed at once"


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
    off(slug); light("doc1", "Zoom")
    until("once off, the button enters fullscreen", lambda: ax(TEXT)["doc1"]["full"]); time.sleep(1.5)
    keys("cmd+", "ctrl+", 3, "ctrl-", "cmd-"); time.sleep(1.5)
    return f"The window went from {before} to {filled['frame']} and back; Option+click and the button once off entered fullscreen"


def yellow(slug):
    docs(2); enable(slug); light("doc1", "Minimize"); step("click the yellow button")
    until("TextEdit hides", lambda: hidden(TEXT)); same("nothing is minimized", minimized(TEXT), [])
    activate(TEXT); light("doc1", "Minimize", "alt"); step("Option+click it")
    until("Option minimizes", lambda: minimized(TEXT) == ["doc1"]); expect("not hidden", not hidden(TEXT))
    off(slug); light("doc2", "Minimize")
    until("once off, it minimizes", lambda: minimized(TEXT) == ["doc1", "doc2"]); expect("not hidden", not hidden(TEXT))
    return "The yellow button hid TextEdit without minimizing; with Option and once off it minimized the window"


def quit_last(slug):
    docs(2); enable(slug); light("doc1", "Close"); step("close the first of two windows")
    until("one window left", lambda: opened(TEXT) == ["doc2"])
    stays("TextEdit keeps running", lambda: runs(TEXT), 2)
    light("doc2", "Close"); step("close the last one")
    until("TextEdit quits", lambda: not runs(TEXT))
    docs(1); keys("cmd+", W, "cmd-"); step("close the last window with Command+W")
    until("Command+W quits too", lambda: not runs(TEXT))
    enable(slug, {"excluded-apps": [TEXT]}); docs(1); light("doc1", "Close"); step("exclude TextEdit")
    stays("an excluded app stays", lambda: runs(TEXT), 2.5)
    enable(slug, {"quit-trigger": "right-click"}); docs(1); light("doc1", "Close")
    stays("a plain click only closes", lambda: runs(TEXT), 2.5)
    docs(1); light("doc1", "Close", button="right"); step("trigger right-click: right click the red button")
    until("the right click quits", lambda: not runs(TEXT))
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
    off(slug); docs(1); light("doc1", "Close")
    until("the window closes", lambda: not opened(TEXT)); stays("once off, TextEdit stays", lambda: runs(TEXT), 2.5)
    return "Closing the last window by button or Command+W quit TextEdit; excluded, with another trigger, or once off it kept running. The red button of a fullscreen window and closing the only window of a menu bar app did not quit; the same app with a Dock icon did"


def red_block(slug):
    docs(2); enable(slug, {"apps": [TEXT]}); light("doc1", "Close"); step("choose TextEdit and click the red button")
    stays("the window stays", lambda: len(opened(TEXT)) == 2)
    light("doc1", "Close", "alt"); step("Option+click it")
    until("Option closes", lambda: opened(TEXT) == ["doc2"])
    ctl("set", slug, json.dumps({"apps": [CALC]})); docs(2); light("doc1", "Close")
    until("other apps close", lambda: opened(TEXT) == ["doc2"])
    ctl("set", slug, json.dumps({"apps": [TEXT]})); off(slug); light("doc2", "Close")
    until("once off, it closes", lambda: not opened(TEXT))
    return "The red button did nothing in TextEdit until Option was held, TextEdit was not chosen, or the feature was off"


def red_hide(slug):
    docs(2); enable(slug, {"apps": [TEXT]}); light("doc1", "Close"); step("close one of two windows")
    until("it closes", lambda: opened(TEXT) == ["doc2"]); expect("not hidden", not hidden(TEXT))
    light("doc2", "Close"); step("click the red button of the last window")
    until("TextEdit hides", lambda: hidden(TEXT))
    activate(TEXT); same("the window is still there", opened(TEXT), ["doc2"])
    light("doc2", "Close", "alt"); step("Option+click it")
    until("Option closes", lambda: not opened(TEXT))
    docs(1); off(slug); light("doc1", "Close")
    until("once off, it closes", lambda: not opened(TEXT)); expect("not hidden", not hidden(TEXT))
    return "The last window's red button hid TextEdit and kept the window; with two windows, Option, or once off it closed"


def poof(slug):
    docs(2); base = len([one for one in read("layers") if one[0] == "Nitfix"])
    look = lambda: len([one for one in read("layers") if one[0] == "Nitfix"]) > base
    enable(slug); light("doc1", "Close"); step("click the red button")
    until("a poof window", look, 1); shot(slug)
    until("the window closes", lambda: opened(TEXT) == ["doc2"])
    until("the poof ends", lambda: not look(), 3)
    off(slug); light("doc2", "Close")
    stays("once off, no poof", lambda: not look(), 0.8)
    same("the window closed", opened(TEXT), [])
    return "A short-lived cloud window appeared where the red button was clicked and the window closed; none once off"


def hide_all(slug):
    docs(1); calculator(); sh("open", HOME); in_front(FINDER)
    hotkey(slug)
    until("no app window on screen", lambda: not visible() & {TEXT, CALC, FINDER}); shot(slug)
    stays("they stay hidden", lambda: not visible() & {TEXT, CALC, FINDER})
    activate(TEXT); step("activate TextEdit again"); expect("only TextEdit comes back", visible() & {TEXT, CALC, FINDER} == {TEXT})
    until("Nitfix gives up its place in the Dock", lambda: not any(one["running"] for one in read("dock") if one["title"] == "Nitfix"))
    hotkey_off(slug); chord(); stays("once off, nothing hides", lambda: TEXT in visible())
    return "TextEdit, Calculator and Finder windows all left the screen while Nitfix stood in with a Dock icon; activating TextEdit brought back only TextEdit, and Nitfix then stayed only among the recent apps of the Dock; once off the keys did nothing"


def isolate(slug):
    docs(3); calculator(); activate(TEXT); first = top()[1]
    hotkey(slug)
    until("Calculator hides", lambda: hidden(CALC)); until("only the front window", lambda: opened(TEXT) == [first])
    same("front app", front(), TEXT); same("the rest is minimized", len(minimized(TEXT)), 2)
    hotkey_off(slug); docs(2); chord(); stays("once off, nothing is minimized", lambda: not minimized(TEXT))
    return f"Calculator was hidden, two TextEdit windows were minimized and {first} stayed in front"


def minimize_all(slug):
    docs(2); calculator(); hotkey(slug)
    until("all minimized", lambda: len(minimized(TEXT)) == 2 and len(minimized(CALC)) == 1)
    hotkey_off(slug); docs(2); chord(); stays("once off, nothing", lambda: not minimized(TEXT))
    return "Both TextEdit windows and Calculator were minimized; once off the keys did nothing"


def minimize_except_front(slug):
    calculator(); docs(3); first = top()[1]; hotkey(slug)
    until("the rest is minimized", lambda: opened(TEXT) == [first] and len(minimized(CALC)) == 1)
    same("front", top(), (TEXT, first))
    hotkey_off(slug); docs(2); chord(); stays("once off, nothing", lambda: not minimized(TEXT))
    return f"Only {first} stayed; two TextEdit windows and Calculator were minimized"


def minimize_app(slug):
    calculator(); docs(3); first = top()[1]; hotkey(slug)
    until("the rest is minimized", lambda: opened(TEXT) == [first])
    same("Calculator stays", minimized(CALC), [])
    hotkey_off(slug); docs(2); chord(); stays("once off, nothing", lambda: not minimized(TEXT))
    return f"Only {first} stayed of three TextEdit windows and Calculator was not touched"


def shrink():
    docs(3); calculator(); activate(TEXT)
    for name in ("doc1", "doc2", "doc3"): desk("minimize", TEXT, name, 1)
    desk("minimize", CALC, "", 1)
    until("all minimized", lambda: len(minimized(TEXT)) == 3 and minimized(CALC))
    desk("activate", TEXT); in_front(TEXT); time.sleep(0.8)
    same("minimized", len(minimized(TEXT)), 3)


def unminimize_all(slug):
    shrink(); hotkey(slug)
    until("all back", lambda: len(opened(TEXT)) == 3 and opened(CALC))
    hotkey_off(slug); shrink(); chord(); stays("once off, nothing", lambda: len(minimized(TEXT)) == 3)
    return "Three TextEdit windows and Calculator came back; once off the keys did nothing"


def unminimize_app(slug):
    shrink(); hotkey(slug)
    until("TextEdit is back", lambda: len(opened(TEXT)) == 3); same("Calculator stays minimized", len(minimized(CALC)), 1)
    hotkey_off(slug); shrink(); chord(); stays("once off, nothing", lambda: len(minimized(TEXT)) == 3)
    return "All three TextEdit windows came back and Calculator stayed minimized"


def unminimize_first(slug):
    shrink(); hotkey(slug)
    until("one is back", lambda: len(opened(TEXT)) == 1); stays("only one", lambda: len(opened(TEXT)) == 1)
    hotkey_off(slug); shrink(); chord(); stays("once off, nothing", lambda: len(minimized(TEXT)) == 3)
    return "Exactly one TextEdit window came back"


def show_desktop(slug):
    docs(2); before = [one["frame"] for one in read("windows") if one["bundle"] == TEXT]
    middle = lambda: any(one["bundle"] == TEXT and one["frame"][0] < 900 and one["frame"][0] + one["frame"][2] > 60 and one["frame"][1] < 700 for one in read("windows"))
    ctl("enable", slug); ui("tray", "io.github.itsthangtran.nitfix"); hotkey(slug)
    until("windows move aside", lambda: not middle(), 4); time.sleep(0.5); shot(slug)
    chord(); step("press it again")
    until("windows return", lambda: [one["frame"] for one in read("windows") if one["bundle"] == TEXT] == before, 5)
    hotkey_off(slug); chord(); stays("once off, nothing moves", middle)
    return "The windows moved off to the edges and came back to the same places"


def next_space(slug):
    return space(slug, 0, 1)


def previous_space(slug):
    return space(slug, 1, 0)


def space(slug, start, goal):
    if len(spaces()["all"]) != 2:
        one_space(); add_space()
    all_spaces = spaces()["all"]
    if spaces()["current"] != all_spaces[start]:
        keys("ctrl+", RIGHT if start else LEFT, "ctrl-")
        until("the starting Space", lambda: spaces()["current"] == all_spaces[start])
        time.sleep(1.2)
    hotkey(slug, press=False)
    began = time.time(); chord(); step("press it")
    until("the other Space", lambda: spaces()["current"] == all_spaces[goal], 4); took = time.time() - began
    time.sleep(1); shot(slug)
    chord(); stays("at the last Space nothing happens", lambda: spaces()["current"] == all_spaces[goal])
    hotkey_off(slug); keys("ctrl+", RIGHT if start else LEFT, "ctrl-")
    until("the system shortcut still works", lambda: spaces()["current"] == all_spaces[start]); time.sleep(1)
    chord(); stays("once off, nothing happens", lambda: spaces()["current"] == all_spaces[start])
    return f"The Space changed after {took:.1f} s including the key press, stopped at the edge, and did not change once off"


def cleanup():
    leave_mission(); one_space(); stop(TEXT, CALC)


run_desk({
    "focus-on-scroll": focus_on_scroll, "mission-control-close": mission_close, "mission-control-minimize": mission_minimize,
    "mission-control-quit": mission_quit, "mission-control-hide": mission_hide, "mission-control-arrows": mission_arrows,
    "unminimize-on-activate": unminimize_on_activate, "guard-command-w": guard_w, "green-button-fill": green,
    "yellow-button-hide": yellow, "quit-on-last-window": quit_last, "red-button-block": red_block, "red-button-hide": red_hide,
    "close-poof": poof, "hide-all-windows": hide_all, "isolate-window": isolate, "minimize-all-windows": minimize_all,
    "minimize-all-except-front": minimize_except_front, "minimize-app-except-front": minimize_app,
    "unminimize-all-windows": unminimize_all, "unminimize-app-windows": unminimize_app, "unminimize-app-first-window": unminimize_first,
    "show-desktop": show_desktop, "next-space": next_space, "previous-space": previous_space, "mission-control-close-space": close_space,
}, "verification/scripts/windows/run.py", cleanup)
