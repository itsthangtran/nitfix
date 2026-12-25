"""Cancelling a shortcut that asks for input is no failure, but a missing shortcut is.

Not a catalog row, so this prints PASS or FAIL and writes no evidence.
Run with: tools/vm.sh lease a verification/scripts/lib/guest.sh utilities/cancelled-shortcut.py
"""
import json, subprocess, time

import drive as d
import shortcut

NAME = "Nitfix Ask"
SLUG = "run-shortcuts-menu"


def install():
    if NAME in shortcut.names():
        return
    subprocess.run(["killall", "Shortcuts"], capture_output=True)
    time.sleep(1)
    d.sh("open", "-a", "Shortcuts")
    d.until("Shortcuts", lambda: d.ui("front") == shortcut.APP, 20)
    time.sleep(3)
    d.ui("key", 45, "cmd")
    time.sleep(3)
    d.ui("click", 870, 104)
    d.ui("type", "Ask for Input")
    time.sleep(3)
    d.ui("double", 817, 151)
    time.sleep(2)
    d.ui("double", 160, 56)
    d.ui("key", 0, "cmd")
    d.ui("type", NAME)
    d.ui("key", d.RETURN)
    d.until("the shortcut", lambda: NAME in shortcut.names(), 20)
    subprocess.run(["killall", "Shortcuts"], capture_output=True)


def runs():
    return subprocess.run(["pgrep", "-fx", f"/usr/bin/shortcuts run -- {NAME}"], capture_output=True).returncode == 0


d.prepare()
d.start_app()
try:
    install()
    d.clear_alerts()
    d.enable(SLUG, {"shortcuts": [NAME]})
    d.ctl("hotkey", SLUG, "cmd+ctrl+alt+6")
    d.ui("key", 22, "cmd+ctrl+alt")
    d.until("the shortcut to run", runs)
    d.until("its question", lambda: d.ui("front") == "com.apple.WorkflowKit.ShortcutsViewService", 15)
    time.sleep(1)
    d.ui("key", d.ESCAPE)
    d.until("the shortcut to end", lambda: not runs())
    d.no_alert(4)
    d.ctl("run", SLUG, "--args", json.dumps({"name": "Nitfix missing shortcut"}))
    said = d.alert(15)
    d.expect(f"no failure in {said}", any("did not work" in text for text in said))
    print("PASS cancelled-shortcut  Escape in the question ended the run without an alert; a missing shortcut still showed one")
    failed = 0
except d.Failed as error:
    d.shot("fail-cancelled-shortcut")
    print(f"FAIL cancelled-shortcut  {error}")
    failed = 1
d.clear_alerts()
d.ctl("set", SLUG, "null")
d.ctl("hotkey", SLUG, "none")
d.ctl("disable", SLUG)
raise SystemExit(failed)
