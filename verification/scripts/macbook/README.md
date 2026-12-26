# Unattended pass on a real Mac

Proves rows that need a screen, a key light, a keyboard driver or an Apple Account, over ssh. ssh itself may not press keys or look at windows. A test copy of Nitfix with the Accessibility permission does that, through a library that is loaded beside it (`harness.m`). Nothing of this is in Nitfix or in a release.

```sh
tools/build.sh cargo xtask bundle --sign -
tools/host.sh on macbook-air test-install     # signs a copy that accepts the library, copies and starts it
# now the owner grants the permission, once
tools/host.sh on macbook-air pass             # every row that needs only Accessibility
tools/host.sh on macbook-air pass textedit-blank-document   # needs Full Disk Access too
tools/host.sh on macbook-air uninstall        # settings back, app, library, socket and permission gone
```

- The permission belongs to the exact copy. A second `test-install` never replaces the app; it brings new scripts and a new library and starts the app again. Only `uninstall` removes the copy.
- As long as the test copy has the permission, any program of the same user could start it with another library and use the permission. Uninstall it right after the pass. The copy also uninstalls itself 2 hours after the last `test-install`, without ssh and after a restart too.
- The socket is in a folder that only the user can open. Requests: press volume, brightness, key light or F1 to F12, hold Shift, send trackpad frames, ask where System Settings or TextEdit shows a given text, count TextEdit documents, quit either app. It never returns text it read.
- `pass` first writes volume, screen brightness, key light, both automatic settings and the function key mode to a file. It puts them back at the end, also after an error or a lost connection. `uninstall` does it if the file is still there.
- It refuses to start while the Mac is locked or in use, and skips a row when System Settings or TextEdit is already open.
- Results are in `verification/runs/macbook-pass.json`. Evidence is written by hand after reading them, with `simulated` and the stand-in named.

Limits: a posted F1 always stays F1, because the keyboard driver translates the real key before an event exists. The trackpad frames replace the real trackpad, so clashes with macOS's own swipes do not show.
