"""Films the clips of the README in the real app. verification/scripts/clips/make.sh turns them into pictures.

Each clip leaves <name>.mov and <name>.json, which lists the keys to show and when they were pressed.
"""
import json, pathlib, signal, subprocess, sys, time

import desk as s
import drive as d

HAND = str(d.HOME / "v/hand")
C, V, X, T = 8, 9, 7, 17
events = []
started = 0.0


def hand(*args):
    d.sh(HAND, *args)


def says(text, seconds=1.4):
    events.append({"text": text, "at": round(time.time() - started, 2), "for": seconds})


def wallpaper():
    """A plain picture of our own, so no art of Apple is in the clips."""
    picture = d.HOME / "v/wallpaper.png"
    d.sh("cp", pathlib.Path(__file__).with_name("wallpaper.png"), picture)
    d.script(f'tell application "System Events" to tell every desktop to set picture to "{picture}"')


def tidy():
    """A light desktop with nothing on it but the windows of the clip."""
    wallpaper()
    d.script('tell application "System Events"\ntell appearance preferences to set dark mode to false\ntell dock preferences to set autohide to true\nend tell')
    d.sh("defaults", "write", "com.apple.finder", "ShowPathbar", "-bool", "false")
    d.sh("killall", "Finder")
    time.sleep(3)


def film(name, act):
    global started
    events.clear()
    movie = d.RUNS / f"{name}.mov"
    movie.unlink(missing_ok=True)
    camera = subprocess.Popen(["screencapture", "-v", "-C", "-x", str(movie)], stdin=subprocess.DEVNULL)
    time.sleep(2.5)
    started = time.time()
    act()
    acted = time.time() - started
    camera.send_signal(signal.SIGINT)
    camera.wait(30)
    lead = started - movie.stat().st_birthtime
    (d.RUNS / f"{name}.json").write_text(json.dumps({"lead": round(lead, 2), "acted": round(acted, 2), "events": events}))
    print(f"filmed {name}, {movie.stat().st_size} bytes")


def item_at(folder, name):
    """The middle of an icon in the Finder window of `folder`, on the screen."""
    x, y, left, top = map(int, d.script(
        "on run argv\n"
        'tell application "Finder"\nset w to first Finder window whose name is (item 1 of argv)\n'
        "set {x, y} to position of item (item 2 of argv) of target of w\nset {l, t, r, b} to bounds of w\n"
        'return (x as text) & "," & y & "," & l & "," & t\nend tell\nend run',
        folder, name,
    ).split(","))
    return left + x, top + y + 32  # Finder counts from below the title bar.


def folder_window(path, box, places):
    d.script(
        "on run argv\n"
        'tell application "Finder"\nset w to make new Finder window to ((POSIX file (item 1 of argv)) as alias)\n'
        "set toolbar visible of w to false\nset current view of w to icon view\n"
        "set o to icon view options of w\nset arrangement of o to not arranged\nset icon size of o to 80\nset text size of o to 13\n"
        f"set bounds of w to {{{', '.join(map(str, box))}}}\nend tell\nend run",
        path,
    )
    for name, (x, y) in places.items():
        d.script(f'on run argv\ntell application "Finder" to set position of item "{name}" of ((POSIX file (item 1 of argv)) as alias) to {{{x}, {y}}}\nend run', path)


RECIPE = """Weekend pancakes

Makes 8. Takes 20 minutes.

200 g flour
2 teaspoons baking powder
1 pinch of salt
2 eggs
300 ml milk
30 g butter, melted

Whisk the flour, baking powder and salt.
Beat the eggs with the milk and the butter.
Pour that into the flour and stir until it is just smooth.
Let it rest for 5 minutes.

Bake small pancakes in a warm pan for 2 minutes on each side.
"""


def document(name, text, box, zoom=3):
    """TextEdit with one document, and nothing else on the desktop."""
    s.stop(s.TEXT)
    d.script('tell application "Finder" to close every Finder window')
    d.write(d.HOME / "v/docs" / f"{name}.txt", text)
    d.sh("open", "-a", "TextEdit", d.HOME / "v/docs" / f"{name}.txt", "--args", "-ApplePersistenceIgnoreState", "YES")
    d.until("the document", lambda: s.opened(s.TEXT) == [name], 20)
    s.desk("place", s.TEXT, name, *box)
    s.in_front(s.TEXT)
    for _ in range(zoom):
        d.ui("key", 24, "cmd")
    time.sleep(0.6)


def cut_paste():
    home = d.HOME / "Documents"
    inbox, trip = home / "Inbox", home / "Weekend"
    for folder in (inbox, trip):
        folder.mkdir(exist_ok=True)  # Finder shows old files of a folder that was made again.
        for old in folder.iterdir():
            old.unlink()
    time.sleep(3)
    d.write(inbox / "Notes.txt", "Bring the good shoes.\n" * 12)
    d.sh("sips", "-s", "format", "pdf", pathlib.Path(__file__).with_name("poster.png"), "--out", inbox / "Tickets.pdf")
    (inbox / "Hotel.pdf").write_bytes(subprocess.run(["cupsfilter", "-i", "text/plain", inbox / "Notes.txt"], capture_output=True).stdout)
    d.script('tell application "Finder"\nactivate\nclose every Finder window\nend tell')
    folder_window(trip, (690, 170, 1160, 520), {})
    folder_window(inbox, (120, 170, 640, 520), {"Tickets.pdf": (110, 130), "Hotel.pdf": (260, 130), "Notes.txt": (410, 130)})
    d.enable("finder-cut-paste")
    hand("glide", 600, 640, 200)
    time.sleep(3)
    at = item_at("Inbox", "Tickets.pdf")

    def act():
        hand("click", *at, 800)
        time.sleep(0.5)
        says("⌘ X")
        d.ui("key", X, "cmd")
        time.sleep(1.3)
        hand("click", 930, 400, 900)
        d.until("Weekend in front", lambda: d.script('tell application "Finder" to get name of front Finder window') == "Weekend")
        time.sleep(0.5)
        says("⌘ V")
        d.ui("key", V, "cmd")
        d.until("the file to move", lambda: (trip / "Tickets.pdf").exists() and not (inbox / "Tickets.pdf").exists())
        time.sleep(1)
        hand("glide", 760, 610, 900)  # The camera misses the last change when nothing moves after it.
        time.sleep(1.8)

    film("cut-paste", act)


def poster():
    """A picture with text that nothing else could copy."""
    picture = d.HOME / "v/Poster.png"
    d.sh("cp", pathlib.Path(__file__).with_name("poster.png"), picture)
    return picture


def copy_text():
    d.sh("killall", "Preview", check=False)
    d.enable("capture-text")
    d.ctl("hotkey", "capture-text", "ctrl+alt+cmd+t")
    document("Note", "", (760, 200, 420, 320), zoom=6)
    d.sh("open", "-a", "Preview", poster())
    d.until("Preview", lambda: s.opened("com.apple.Preview"))
    s.desk("place", "com.apple.Preview", "Poster.png", 90, 130, 620, 460)
    time.sleep(2)
    # The first recognition after a start of macOS loads its models for minutes.
    d.set_clipboard("")
    d.ui("key", T, "ctrl+alt+cmd")
    time.sleep(1.5)
    hand("drag", 130, 230, 680, 560)
    d.until("the models", lambda: d.clipboard().strip(), 240)
    print("read:", repr(d.clipboard()))
    for _ in range(20):  # On a fresh VM macOS asks about the first capture, on top of everything.
        if "Allow" in d.ui("texts", d.ALERTS, check=False):
            d.answer("Allow")
            break
        time.sleep(0.5)
    d.set_clipboard("")
    hand("glide", 400, 680, 200)
    time.sleep(2)

    def act():
        time.sleep(0.4)
        says("⌃ ⌥ ⌘ T")
        d.ui("key", T, "ctrl+alt+cmd")
        time.sleep(1.2)
        hand("drag", 130, 230, 680, 560, 1200)
        d.until("the text", lambda: d.clipboard().strip(), 15)
        time.sleep(0.6)
        hand("click", 970, 400, 800)
        time.sleep(0.4)
        says("⌘ V")
        d.ui("key", V, "cmd")
        time.sleep(2)

    film("copy-text", act)
    s.stop(s.TEXT)
    d.sh("killall", "Preview", check=False)


def green_button():
    document("Recipe", RECIPE, (330, 150, 600, 420))
    d.enable("green-button-fill")
    hand("glide", 700, 640, 200)
    time.sleep(1)
    x, y = s.read("button", s.TEXT, "Recipe", "Zoom")

    def act():
        hand("click", x, y, 900)
        says("Click")
        time.sleep(0.3)
        hand("glide", 640, 500, 600)
        time.sleep(1.2)
        a, b = s.read("button", s.TEXT, "Recipe", "Zoom")
        hand("click", a, b, 900)
        says("Click again")
        time.sleep(0.3)
        hand("glide", 700, 640, 700)
        time.sleep(1.2)

    film("green-button", act)
    s.stop(s.TEXT)


def cat_mode():
    document("Recipe", RECIPE, (330, 150, 600, 420))
    d.enable("cat-mode")
    hand("glide", 700, 640, 200)
    time.sleep(1)

    def act():
        d.tray("Cat mode")
        time.sleep(1.6)
        says("Paws on the keyboard", 2.2)
        for _ in range(3):
            d.ui("type", "ghjkl")
            time.sleep(0.6)
        time.sleep(0.4)
        says("⌘ ⌘ ⌘ ⌘ ⌘ ⌘", 1.8)
        d.ui("commands", 6, 200)
        time.sleep(1.8)

    film("cat-mode", act)
    d.shot("cat-mode-after")
    s.stop(s.TEXT)


clips = {"cut-paste": cut_paste, "copy-text": copy_text, "green-button": green_button, "cat-mode": cat_mode}
d.sh("swiftc", "-swift-version", "5", "-o", HAND, pathlib.Path(__file__).with_name("hand.swift"), timeout=200)
d.prepare()
tidy()
for name in sys.argv[1:] or clips:
    clips[name]()
