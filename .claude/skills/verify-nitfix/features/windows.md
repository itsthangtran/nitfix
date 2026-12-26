# Command+Q, the Dock and window buttons

Run `verification/scripts/run.sh bundle` once per app commit, then `verification/scripts/run.sh <a|b> windows/run.py [slug...]`. Give `quit-on-last-window` and `unminimize-on-activate` a lease each; the other three fit in one.

- Windows, tiles and Spaces are read by `lib/desk.swift`, which also posts the clicks and keys. `lib/desk.py` places TextEdit's documents.
- TextEdit frees a closed window, but many apps keep theirs in memory. `sample()` builds an app that does, with or without a Dock icon.
- Dragging a Dock tile changes the Dock of the lane for good, so the script drags towards the side that has room.
- A case that adds a Space removes it through Mission Control. After a lease that ended early, the next `unminimize-on-activate` cleans up.
