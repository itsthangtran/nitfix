"""Picks answers from the lists in the Shortcuts editor by hand, as a user does, and runs the shortcut."""
import os, plistlib, sqlite3, sys

sys.argv = ["run.py", "none"]
HERE = os.path.dirname(os.path.abspath(__file__))
exec(open(f"{HERE}/run.py").read().split('two_state("keep-awake"')[0].replace("__file__", repr(f"{HERE}/run.py")))
FEATURE = "auto-quit-apps"


def saved():
    db = sqlite3.connect(f"file:{os.path.expanduser('~/Library/Shortcuts/Shortcuts.sqlite')}?mode=ro", uri=True)
    row = db.execute("SELECT a.ZDATA FROM ZSHORTCUTACTIONS a JOIN ZSHORTCUT s ON a.ZSHORTCUT = s.Z_PK"
                     " WHERE s.ZNAME = 'nf-pick'").fetchone()
    return plistlib.loads(row[0])[0]["WFWorkflowActionParameters"].get("change")


def run():
    osa('tell application "Shortcuts" to activate')
    osa('tell application "System Events" to keystroke "r" using command down')
    asked = until(allow, 6)
    time.sleep(3)
    return state(FEATURE) + (" after a question" if asked else "")


def pick(title):
    click(*TOKEN)
    time.sleep(2)
    shot(f"pick-{title}-list")
    osa(f'tell application "System Events" to keystroke "{title}"')
    time.sleep(1)
    key("return")
    time.sleep(1.5)
    shot(f"pick-{title}-done")
    time.sleep(3)


# The start of the choice, which is there for every answer.
TOKEN = (217, 125)
with open("/tmp/nitfix/spec.json", "w") as file:
    json.dump({"nf-pick": [{"action": "SetAutoQuit", "args": {}, "returns": False}]}, file)
IDS = json.loads(sh("python3", f"{HERE}/make.py", "/tmp/nitfix/spec.json"))
sh("killall", "siriactionsd")
time.sleep(1)
sh("open", "-a", "Shortcuts")
time.sleep(4)
osa('tell application "System Events" to tell process "Shortcuts" to click button 1 of sheet 1 of window 1')
time.sleep(1)
sh("open", f"shortcuts://open-shortcut?id={IDS['nf-pick']}")
time.sleep(4)
shot("pick-open")
state(FEATURE, "off")
for title, want in (("On", "on"), ("Off", "off")):
    pick(title)
    print("picked", title, "saved", saved(), "runs", [run(), run(), run()], "expected", want)
state(FEATURE, "off")
sh("killall", "Shortcuts")
