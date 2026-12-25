"""Steps every Finder menu check shares."""
import drive as d


def names(paths, container):
    return ", ".join(d.pathlib.Path(p).name for p in paths) if paths else f"empty area of {d.pathlib.Path(container).name}"


def on(slug, options=None):
    d.step(f"turn on {slug}" + (f" with {options}" if options else ""))
    d.enable(slug, options)


def rows(paths=(), container=None):
    return d.finder_menu(paths, container)


def pick(titles, paths=(), container=None, mods="none"):
    held = "" if mods == "none" else f" with {mods} held"
    d.step(f"right click {names(paths, container)} in Finder and click {' > '.join(titles)}{held}")
    d.finder_pick(titles, paths, container, mods)


def copied(titles, wanted, paths=(), container=None):
    d.set_clipboard("before")
    pick(titles, paths, container)
    d.until("the clipboard to change", lambda: d.clipboard() != "before")
    d.same("clipboard", d.clipboard(), wanted)
    d.step("read the clipboard")


def absent(title, paths=(), container=None):
    shown = d.titles(rows(paths, container))
    d.expect(f"{title!r} shows for {names(paths, container)}", not any(row.startswith(title) for row in shown))
    d.step(f"right click {names(paths, container)}: no {title} row")


def off(slug, title, paths=(), container=None):
    """Turned off, Finder's menu is as macOS ships it."""
    d.ctl("disable", slug)
    absent(title, paths, container)
    d.step(f"turned {slug} off first, so Finder's menu is back to normal")
