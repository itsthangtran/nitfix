# Finder and disks

`verification/scripts/finder/run.py` proves cut and paste, Option+N, the four Finder menu items and Eject all disks. Run `verification/scripts/run.sh bundle` once per app commit, then `verification/scripts/run.sh <a|b> finder/run.py [slug…]`. It leases the lane, prints PASS or FAIL per slug and writes evidence for each pass. A lease ends after 280 seconds, so split the slugs over two runs.

- **Keys and clicks:** the ones under test come from `lib/ui.swift`, which posts them through the window server. AppleScript is only for setup and for reading Finder.
- **Results:** slow items return at once and report failures in an alert. Check files, disks, shells and windows, never the output of `nitfixctl`.
- **Fixtures:** `drive.fresh(slug)` gives an empty folder in `~/Documents/verify`.
- **Stand-in:** a small app with Warp's identifier takes the place of Warp. CotEditor comes from Homebrew, so the first run of `finder-menu.open-in-app` needs the network.

## Gotchas

- Finder offers its own rows with the same titles. Ours comes last.
- Menus also hold hidden Option key variants. `ui.swift` skips them.
- An item can be on while its row is missing, if the Finder extension is not running. The script prints a `health:` line about it.
- Alerts belong to UserNotificationCenter: use `drive.alert()` and `drive.answer(button)`. An old alert stays on screen, so read the first failure in a log and distrust the ones after it.
- Plain Finder pastes text as a `.textClipping` file and pastes copied files. A file in the folder proves nothing until you check that the original left.
- Terminal must be closed before the Warp check, because a running terminal wins.
