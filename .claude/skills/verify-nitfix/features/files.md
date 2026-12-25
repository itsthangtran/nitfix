# Files

Run `verification/scripts/run.sh <lane> files/downloads-and-disks.py [slug…]`. Run `archive-downloads` alone: it moves the clock 40 days, and macOS then cleans `/tmp`.

- **Watchers** (`lowercase-extensions`, `open-ics-downloads`): put a file in `~/Downloads` and wait. They act a few seconds after the file stops changing.
- **Actions** (`eject-all-disks`, `empty-trash`): turn them on, then click their row in the menu bar menu.
- `archive-downloads` checks 5 seconds after it is turned on. The date added cannot be set, so move the clock.

Gotcha: a click on the menu bar icon sometimes opens no menu, mostly after a click in Settings. `drive.tray()` clicks again and prints a note.
