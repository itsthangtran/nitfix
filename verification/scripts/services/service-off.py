"""A service that is off explains itself. Not a catalog feature, so it writes no evidence."""
import sys, time

import drive as d

APP = "io.github.itsthangtran.nitfix"


def off_is_explained():
    """Any service that is off: an alert says so, and its button opens the page of the feature."""
    f = d.fresh("service-off")
    a = d.write(f / "a.txt")
    said = "Turn on Copy Path in Nitfix first"
    page = lambda: 'identifier="switch-service.copy-path"' in d.ui("dump", APP)
    d.ctl("disable", "service.copy-path")
    d.ui("press", APP, "General")
    d.until("another page", lambda: not page())
    d.set_clipboard("untouched")
    d.service("Copy Path", [a])
    text = d.alert()
    d.expect(f"alert {text}", said in text and "Open Settings" in text)
    d.shot("service-off")
    d.answer("Cancel")
    d.expect("Cancel opens no page", not page())
    d.same("clipboard", d.clipboard(), "untouched")
    d.expect("the service is still off", not d.states()["service.copy-path"]["enabled"])
    d.service("Copy Path", [a])
    d.alert()
    d.answer("Open Settings")
    d.until("the page of the service", page)
    d.until("Settings in front", lambda: d.ui("front") == APP)
    time.sleep(0.6)
    d.shot("service-off-page")
    d.same("clipboard", d.clipboard(), "untouched")
    d.expect("the service is still off", not d.states()["service.copy-path"]["enabled"])
    return f"{said!r} with Open Settings and Cancel; Cancel changed nothing, Open Settings showed the page with the switch"


d.prepare()
d.start_app()
d.clear_alerts()
try:
    print(f"PASS services.off_is_explained  {off_is_explained()}")
except Exception as error:
    d.shot("fail-service-off")
    sys.exit(f"FAIL services.off_is_explained  {error}")
