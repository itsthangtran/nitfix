# Nitfix

A macOS 27 menu bar app that fixes a few daily annoyances and works right after a person turns it on. It is not a copy of Supercharge.

- Few features, all proven. A new one must fix a daily annoyance, need no setup, and not repeat macOS. Delete what nobody uses.
- Nothing on the Mac changes before the person confirms, and everything returns when a feature is off or the app is gone. Only a muted microphone and hidden desktop icons last, because the person asked for them.
- Start non-trivial work with `/pstack:poteto-mode`.
- `cargo xtask check` is the gate. CI runs the same command.
- Prove behavior with the `verify-nitfix` skill. A feature is verified only with evidence from the running app.
- Write features from public behavior only. Never copy code, text or art from another app.
- When a mistake repeats, add a type, lint or test. Add a line here only when none of those can catch it.
