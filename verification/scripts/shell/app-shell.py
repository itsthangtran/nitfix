"""The app shell: menu bar menu, Settings window, switches, links, launch at login and quit.

These are not catalog features, so this prints PASS or FAIL and writes no evidence.
"""
import json, subprocess, sys

import drive as d

APP = "Nitfix"
EXTENSION = "io.github.itsthangtran.nitfix.finder"


def windows():
    return json.loads(d.ui("windows", APP))


def tray():
    return d.titles(json.loads(d.ui("tray", APP)))


def pid():
    return d.sh("pgrep", "-x", "nitfix", check=False)


def menu_opens():
    d.ctl("enable", "dark-mode-toggle", check=False)
    rows = tray()
    for row in ("Settings…", "Launch at login", "Quit Nitfix"):
        d.expect(f"{row} is missing from {rows}", row in rows)
    return ", ".join(rows)


def menu_opens_every_time():
    """A click must open the menu whatever Nitfix was doing just before."""
    missed = {}
    link_opens()
    for hold in ("30", "80", "150"):
        for pause in (0.3, 1):
            key = f"{hold} ms press after {pause} s"
            missed[key] = 0
            for _ in range(8):
                d.ui("press", APP, "switch-finder-menu.copy-path")
                d.time.sleep(pause)
                done = subprocess.run([d.UI, "tray", APP], capture_output=True, env={**d.os.environ, "HOLD_MS": hold})
                if done.returncode:
                    missed[key] += 1
                    d.shot("tray-missed")
    d.expect(f"missed clicks: {missed}", not any(missed.values()))
    return "48 of 48 clicks opened the menu"


def settings_reopens():
    for _ in range(3):
        d.ui("tray", APP, "Settings…")
        d.until("the Settings window", windows)
        d.until("Settings in front", lambda: d.ui("front") == "io.github.itsthangtran.nitfix")
        d.ui("key", 13, "cmd")
        d.until("Settings to close", lambda: not windows())
    return "opened from the menu and closed with Command+W three times"


def link_opens():
    d.sh("open", "nitfix://feature/finder-menu.copy-path")
    d.until("the Finder menu page", lambda: "Finder menu" in d.ui("texts", APP) and windows())
    d.until("the row", lambda: "switch-finder-menu.copy-path" in d.ui("dump", APP))
    return "nitfix://feature/finder-menu.copy-path opened its page"


def switch_clicks():
    slug = "finder-menu.copy-path"
    d.ctl("disable", slug)
    d.sh("pluginkit", "-e", "default", "-i", EXTENSION)
    link_opens()
    d.ui("press", APP, f"switch-{slug}")
    d.until("the engine to turn it on", lambda: d.states()[slug]["enabled"])
    d.same("switch", d.ui("value", APP, f"switch-{slug}"), "1")
    d.expect("the Finder extension was not turned on", d.sh("pluginkit", "-m", "-i", EXTENSION).startswith("+"))
    d.ui("press", APP, f"switch-{slug}")
    d.until("the engine to turn it off", lambda: not d.states()[slug]["enabled"])
    return "a click turned the feature and the Finder extension on, a second click turned the feature off"


def extension_off_is_explained():
    slug = "finder-menu.copy-path"
    d.ctl("disable", slug)
    d.sh("pluginkit", "-e", "ignore", "-i", EXTENSION)
    d.time.sleep(5.5)
    try:
        d.ctl("enable", slug)
        problem = d.states()[slug].get("problem") or ""
        d.expect(f"no hint in {problem!r}", "Finder extension is off" in problem)
        link_opens()
        d.shot("shell-extension-off")
    finally:
        d.sh("pluginkit", "-e", "use", "-i", EXTENSION)
        d.ctl("disable", slug)
    return problem


def login_registers():
    def state():
        text = d.sh("bash", "-c", "sudo sfltool dumpbtm | grep -A9 -E 'Name: +Nitfix' | grep -m1 Disposition", check=False)
        return "on" if "[enabled" in text else "off" if "[disabled" in text else "never registered" if not text else text

    def switch():
        d.sh("open", "nitfix://")
        return d.until("the switch", lambda: d.ui("value", APP, "switch-launch-at-login"))

    if switch() == "1":
        d.ui("press", APP, "switch-launch-at-login")
    d.until("launch at login to be off", lambda: state() != "on" and switch() == "0")
    d.ui("tray", APP, "Launch at login")
    d.until("an enabled login item after the menu click", lambda: state() == "on")
    d.until("the switch to follow", lambda: switch() == "1")
    d.shot("shell-general")
    d.ui("press", APP, "switch-launch-at-login")
    d.until("a disabled login item after the switch click", lambda: state() == "off")
    d.same("switch", switch(), "0")
    return "the menu click registered the login item and the Settings switch disabled it again"


def quit_works():
    old = pid()
    d.ui("tray", APP, "Quit Nitfix")
    d.until("the app to quit", lambda: not pid())
    d.expect("Finder still shows Nitfix rows", "Copy Path" not in d.titles(d.finder_menu(container=d.fresh("quit"))))
    d.start_app()
    return f"pid {old} ended, then the app started again as {pid()}"


failed = 0
d.prepare()
d.start_app()
for check in (menu_opens, menu_opens_every_time, settings_reopens, link_opens, switch_clicks, extension_off_is_explained, login_registers, quit_works):
    if sys.argv[1:] and check.__name__ not in sys.argv[1:]:
        continue
    try:
        print(f"PASS shell.{check.__name__}  {check()}", flush=True)
    except (d.Failed, subprocess.TimeoutExpired) as error:
        failed = 1
        d.shot(f"fail-shell-{check.__name__}")
        subprocess.run([d.UI, "key", str(d.ESCAPE)])
        print(f"FAIL shell.{check.__name__}  {error}", flush=True)
sys.exit(failed)
