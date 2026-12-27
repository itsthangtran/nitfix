# Finder and disks

`verification/scripts/finder/run.py` proves cut and paste, Option+N and Eject all disks. Run `verification/scripts/run.sh bundle` once per app commit, then `verification/scripts/run.sh <a|b> finder/run.py [slug…]`. It leases the lane, prints PASS or FAIL per slug and writes evidence for each pass.

- **Keys and clicks:** the ones under test come from `lib/ui.swift`, which posts them through the window server. AppleScript is only for setup and for reading Finder.
- **Results:** slow items return at once and report failures in an alert. Check files and disks, never the output of `nitfixctl`.
- **Fixtures:** `drive.fresh(slug)` gives an empty folder in `~/Documents/verify`.

## Gotchas

- On a clean start the Welcome window covers the middle of the desktop.
- Menus also hold hidden Option key variants. `ui.swift` skips them.
- Alerts belong to UserNotificationCenter: use `drive.alert()` and `drive.answer(button)`. An old alert stays on screen, so read the first failure in a log and distrust the ones after it.
- Plain Finder pastes text as a `.textClipping` file and pastes copied files. A file in the folder proves nothing until you check that the original left.
