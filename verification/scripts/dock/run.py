"""Dock group: guest.sh dock/run.py [slug...]"""
from desk import *

LEDGER = HOME / "Library/Application Support/Nitfix/dock-settings.json"


def pref(key):
    return sh("defaults", "read", "com.apple.dock", key, check=False) or None


def dock_settled():
    until("the Dock", lambda: read("dock"), 15)
    time.sleep(1.5)


def active(slug):
    calculator(); docs(3); click_tile("TextEdit")
    stays("before, a click on the active app does nothing", lambda: not hidden(TEXT))
    enable(slug); time.sleep(0.6); click_tile("TextEdit"); step("click the tile of the active TextEdit")
    until("it hides", lambda: hidden(TEXT)); time.sleep(0.6)
    click_tile("TextEdit"); step("click it again")
    in_front(TEXT); until("it is back", lambda: not hidden(TEXT), 2); time.sleep(0.6)
    ctl("set", slug, json.dumps({"action": "minimize", "unminimize-all": True})); time.sleep(0.8)
    click_tile("TextEdit"); step("action minimize: click it")
    until("all minimized", lambda: len(minimized(TEXT)) == 3); time.sleep(1); activate(CALC)
    click_tile("TextEdit"); step("unminimize-all: click it while another app is active")
    until("all windows return", lambda: len(opened(TEXT)) == 3)
    ctl("set", slug, json.dumps({"action": "cycle"})); time.sleep(0.8); activate(TEXT); first = top()[1]
    click_tile("TextEdit"); until("another window in front", lambda: top()[1] != first); second = top()[1]; time.sleep(0.5)
    click_tile("TextEdit"); until("the third window in front", lambda: top()[1] not in (first, second)); step("action cycle: click it twice")
    ctl("set", slug, "{}"); time.sleep(0.8)
    click_tile("TextEdit", hold=1200); until("a long press opens the Dock's menu", lambda: tile("TextEdit")["menu"], 3); step("hold the button: the Dock's own menu opens")
    shot(slug); expect("a long press does not hide", not hidden(TEXT)); keys(ESCAPE); time.sleep(0.6)
    order = [one["title"] for one in read("dock")]
    x, y = center(tile("TextEdit")["frame"]); desk("drag", x, y, x + (130 if x < 400 else -130), y); time.sleep(1.2); step("drag the tile sideways")
    expect("dragging still moves the tile", [one["title"] for one in read("dock")] != order)
    off(slug); activate(TEXT); click_tile("TextEdit"); stays("once off, nothing", lambda: not hidden(TEXT))
    return "Clicks hid, minimized, restored or cycled TextEdit as set; a long press and a drag stayed with the Dock; before and once off a click did nothing"


def middle(slug):
    calculator(); docs(1); click_tile("TextEdit", "middle"); stays("before, nothing quits", lambda: runs(TEXT))
    keys(ESCAPE); enable(slug); time.sleep(0.6); click_tile("TextEdit", "middle"); step("middle click the tile")
    until("TextEdit quits", lambda: not runs(TEXT))
    docs(1); ui("type", "unsaved"); time.sleep(0.4); keys("cmd+", N, "cmd-"); time.sleep(0.6); ui("type", "draft"); time.sleep(0.5)
    click_tile("TextEdit", "middle"); stays("unsaved text keeps it running", lambda: runs(TEXT), 1.5)
    click_tile("TextEdit", "middle", "alt"); step("Option+middle click with unsaved text")
    until("force quit", lambda: not runs(TEXT), 4)
    ctl("set", slug, json.dumps({"action": "hide"})); docs(1); time.sleep(0.5); click_tile("TextEdit", "middle"); step("action hide")
    until("it hides", lambda: hidden(TEXT)); expect("still running", runs(TEXT))
    ctl("set", slug, json.dumps({"action": "minimize"})); docs(2); time.sleep(0.5); click_tile("TextEdit", "middle"); step("action minimize")
    until("minimized", lambda: len(minimized(TEXT)) == 2)
    ctl("set", slug, "{}"); off(slug); docs(1); click_tile("TextEdit", "middle"); stays("once off, nothing quits", lambda: runs(TEXT)); keys(ESCAPE)
    return "Middle click quit TextEdit, Option+middle click ended it with unsaved text, and hide and minimize worked as set; nothing before and once off"


def shift(slug):
    docs(1); calculator(); enable(slug); time.sleep(0.6); click_tile("TextEdit", mods="shift"); step("Shift+click TextEdit behind Calculator")
    in_front(TEXT); until("a new window", lambda: len(ax(TEXT)) == 2)
    stop(TEXT); time.sleep(1)
    tiles = [one["title"] for one in read("dock")]
    if "Maps" in tiles:
        click_tile("Maps", mods="shift"); step("Shift+click an app that is not running")
        until("it starts", lambda: runs("com.apple.Maps"), 15); stop("com.apple.Maps")
    docs(1); calculator(); off(slug); click_tile("TextEdit", mods="shift"); time.sleep(1.2)
    expect("once off, no new window", not runs(TEXT) or len(ax(TEXT)) == 1)
    return "Shift+click brought TextEdit forward and opened a new window; once off it opened none"


def folder(slug):
    path = HOME / "Downloads"; write(path / "inside.txt", "x")
    found = [one for one in read("dock") if one["kind"] == "AXFolderDockItem"]
    expect("a folder in the Dock", found); name = found[0]["title"]
    script('tell application "Finder" to close every Finder window')
    enable(slug); time.sleep(0.8); click_tile(name); step(f"click the {name} folder in the Dock")
    until("Finder shows it", lambda: name in ax(FINDER)); in_front(FINDER)
    inside = lambda: " ".join(tile(name)["inside"]) + " ".join(one["title"] for one in read("dock"))
    click_tile(name, "right"); step("right click it")
    until("the stack opens", lambda: "inside.txt" in inside(), 3); print("  stack:", inside()[:300], flush=True); shot(slug); keys(ESCAPE); time.sleep(0.8)
    click_tile(name, "right", "alt"); step("Option+right click it")
    until("the Dock's menu opens", lambda: "sort by" in inside().lower(), 3); expect("no stack", "inside.txt" not in inside()); keys(ESCAPE); time.sleep(0.8)
    script('tell application "Finder" to close every Finder window')
    off(slug); click_tile(name); stays("once off, Finder does not open it", lambda: name not in ax(FINDER)); keys(ESCAPE)
    return f"A click opened {name} in Finder, a right click its stack, Option+right click the Dock's menu; once off a click opened no Finder window"


def edge():
    """Whether the hidden Dock comes up with the pointer at the bottom edge."""
    def strip():
        sh("screencapture", "-x", "-t", "bmp", "-R", "300,700,400,50", "/tmp/strip.bmp")
        return pathlib.Path("/tmp/strip.bmp").read_bytes()
    desk("move", 512, 400); time.sleep(1.5)
    away, tiles = strip(), read("dock")[0]["frame"]
    desk("move", 512, 767); began = time.time(); desk("move", 513, 767.5)
    took = None
    while took is None and time.time() - began < 3:
        if strip() != away: took = time.time() - began
    print(f"  Dock after {took}, tile {tiles} then {read('dock')[0]['frame']}", flush=True)
    desk("move", 512, 400); time.sleep(1)
    return took


def fullscreen_edge():
    """Seconds until the Dock appears over a fullscreen window, or None."""
    docs(1); keys("cmd+", "ctrl+", 3, "ctrl-", "cmd-"); until("fullscreen", lambda: ax(TEXT)["doc1"]["full"]); time.sleep(1.5)
    step("the same over a fullscreen window"); seen = edge(); stop(TEXT); time.sleep(1.5)
    return seen


def block(slug):
    before = pref("autohide"), pref("autohide-delay")
    enable(slug); dock_settled(); step("turn it on and hold the pointer at the bottom edge for three seconds")
    same("the Dock does not appear", edge(), None); shot(slug)
    seen = fullscreen_edge(); print("  fullscreen edge:", seen, flush=True); expect("the Dock still appears in fullscreen", seen)
    sh("pkill", "-9", "-x", "nitfix"); time.sleep(0.5); start_app(); dock_settled(); step("kill the app and start it again")
    same("still blocked", edge(), None)
    off(slug); dock_settled()
    same("the settings return", (pref("autohide"), pref("autohide-delay")), before); expect("no leftover record", not LEDGER.exists())
    return f"The Dock stayed hidden for three seconds at the edge, also after a crash, and still appeared over a fullscreen window; the settings went back to {before}"


def delay(slug):
    sh("defaults", "write", "com.apple.dock", "autohide", "-bool", "true"); sh("killall", "Dock"); time.sleep(1); dock_settled()
    try:
        before = pref("autohide-delay"); slow = edge(); expect("the Dock appears before", slow)
        enable(slug, {"delay": 1.5}); dock_settled(); long = edge(); step("set the delay to 1.5 s and time the Dock")
        ctl("set", slug, json.dumps({"delay": 0})); dock_settled(); fast = edge(); step("set it to 0 and time it again")
        expect(f"the delay follows the setting: {slow}, {long}, {fast}", long and fast and long > 1.4 and fast < 0.6)
        off(slug); dock_settled(); same("the setting returns", pref("autohide-delay"), before)
        return f"At the edge the Dock began to appear after {slow:.2f} s before, {long:.2f} s with 1.5 and {fast:.2f} s with 0; the setting went back to {before}"
    finally:
        sh("defaults", "delete", "com.apple.dock", "autohide", check=False); sh("killall", "Dock"); time.sleep(1)


def spacers(slug):
    kinds = lambda key: re.findall(r'"tile-type" = "?([a-z-]*spacer[a-z-]*)', sh("defaults", "read", "com.apple.dock", key, check=False))
    count = lambda: len(read("dock"))
    saved = sh("defaults", "export", "com.apple.dock", "-")
    dock_settled()
    try:
        ctl("enable", slug); tiles = count()
        hotkey(slug); until("a spacer in the apps", lambda: kinds("persistent-apps") == ["spacer-tile"]); dock_settled(); expect("one more tile", count() > tiles)
        ctl("set", slug, json.dumps({"section": "trash", "size": "small"})); chord(); step("choose small and the Trash section, press it")
        until("a small spacer next to the Trash", lambda: kinds("persistent-others") == ["small-spacer-tile"]); dock_settled(); shot(slug)
        hotkey_off(slug); chord(); time.sleep(1); same("once off, no more", (len(kinds("persistent-apps")), len(kinds("persistent-others"))), (1, 1))
        return "The hotkey added a regular spacer to the apps and a small one next to the Trash, and the Dock showed them"
    finally:
        sh("defaults", "import", "com.apple.dock", "-", input=saved); sh("killall", "Dock"); time.sleep(1); dock_settled()


def swipe(slug):
    docs(2); calculator(); enable(slug); time.sleep(0.8)
    desk("move", *center(tile("TextEdit")["frame"])); time.sleep(1); step("hover TextEdit's tile while Calculator is active")
    desk("notify", "com.apple.expose.front.awake")
    until("TextEdit's windows", lambda: {one["bundle"] for one in (read("mission") or {"windows": []})["windows"]} == {TEXT}, 4); shot(slug)
    keys(ESCAPE); time.sleep(1)
    return "PARTIAL: opened App Exposé by notification instead of a swipe"


import re
run_desk({"dock-click-active-app": active, "dock-middle-click": middle, "dock-shift-click-window": shift, "dock-folder-opens-finder": folder,
          "dock-block-edge-reveal": block, "dock-no-delay": delay, "dock-spacers": spacers, "dock-swipe-expose": swipe},
         "verification/scripts/dock/run.py", lambda: (stop(TEXT, CALC), desk("move", 500, 300)))
