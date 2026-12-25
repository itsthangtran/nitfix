# Nitfix

A macOS 27 menu bar app with more than 200 small fixes, each off until a person turns it on.

- Start non-trivial work with `/pstack:poteto-mode`.
- `cargo xtask check` is the gate. CI runs the same command.
- Prove behavior with the `verify-nitfix` skill. A feature is verified only with evidence from the running app.
- Write features from public behavior only. Never copy code, text or art from another app.
- When a mistake repeats, add a type, lint or test. Add a line here only when none of those can catch it.
