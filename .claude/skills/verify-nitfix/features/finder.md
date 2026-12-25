# Finder group

Six scripts prove the group: `keys.sh`, `actions.sh`, `transfer.sh`, `volume.sh`, `columns.sh` and `dock.sh` in `verification/scripts/finder/`. Each prints `PASS` or `FAIL` per slug. `evidence.sh <log> <script> <commit> <slug>` writes the evidence file and refuses when the log has a failure for that slug.

## Reach

- `input.js` posts keys, clicks and held modifiers through the window server, so the event tap sees them.
- Use `osascript` for setup and for reading Finder. The keys and clicks under test must come from `input.js`.
- `fit-columns-now`, `invert-finder-selection`, `move-selection-to` and `copy-selection-to` have a shortcut only while the feature is on.

## Gotchas

- A run before yours may leave the display asleep, alerts on screen, Mission Control open or the Dock hidden. `lib.sh` clears the first three and prints `BLOCKED` when Finder cannot come to the front; `dock.sh` shows the Dock.
- An alert from an earlier failure stays on screen. Read the first failure in a log and distrust the ones after it.
- Plain Finder has its own Control+I and changes the selection. Compare with the inverted result, not with the old selection.
- Plain Finder pastes text as a `.textClipping` file and an image as a PNG. Only a `.txt` file, or a JPEG with the JPEG option, proves `paste-as-file`.
- `show-hidden-files` and `auto-column-width` restart Finder when switched on and off. Wait four seconds.
- Finder reports an object instead of an alias for `insertion location`. Ask that object for its `URL`.

ForkLift: `forklift.sh` downloads the official app into the VM and uses its trial. After each `open` it adds a tab, so quit it before a check that needs a clean list.

## Not provable here

- Names from Apple Intelligence need a Mac that has it.
