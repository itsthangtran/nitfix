"""Closes the first screen both ways, on fresh launches. Nitfix must stay, change nothing and ask again next time."""
import time

import drive as d
import shell as s


def closes(how, wait):
    def check():
        s.launch(clean=True)
        s.first_screen()
        time.sleep(wait)
        before = s.pid()
        s.press("choose-green-button-fill")
        s.close(how)
        time.sleep(3)
        d.same("pid", s.pid(), before)
        d.expect("settings were written", not s.SETTINGS.exists())
        d.expect("the login item was registered", not s.login_item())
        d.same("menu", d.titles(s.menu_rows()), s.APP_ROWS)
        s.launch()
        s.first_screen()
        return f"pid {before} stayed, nothing changed, and the screen came back"

    check.__name__ = f"{how.lower().replace(' ', '-').replace('+', '-')}-after-{wait}-s"
    return check


d.prepare()
s.main([closes(how, wait) for wait in (0, 3) for how in ("red button", "Command+W")])
