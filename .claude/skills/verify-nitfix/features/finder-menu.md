# Finder menu

Run `verification/scripts/run.sh bundle` once per app commit, then `verification/scripts/run.sh <a|b> finder-menu/<script>.py [slug…]`. It leases the lane, prints PASS or FAIL per slug and writes evidence for each pass. Keep a run to about ten slugs, or it hits the lease limit.

- **Scripts:** `read-and-copy.py`, `change-files.py`, `move-and-copy.py`, `open-elsewhere.py`.
- **Reach:** turn on the item, then right click a file, several files, or the empty area of a list view window.
- **Drive:** `items.pick([title, child], paths)` or `pick(..., container=folder)`. `rows()` lists the menu, `absent()` checks a file type without the row, `off()` checks the menu after turning the item off.
- **Fixtures:** `drive.fresh(slug)` gives an empty folder in `~/Documents/verify`.

Gotchas:
- Finder offers its own rows with the same titles (Show Original, Open in New Window). Ours comes last.
- Menus also hold hidden Option key variants. `ui.swift` skips them.
- The item can be on while its row is missing, if the Finder extension is not running. The script prints a `health:` line about it.
- Confirmation alerts belong to UserNotificationCenter: use `drive.alert()` and `drive.answer(button)`.
- Changing the clipboard right after Cut races with the cut. Wait a moment.
- Finder hides `.app` in names, and AppleScript resolves a symlink before selecting it. Click it instead.
