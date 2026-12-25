# Notifications

Run `verification/scripts/input/verify.sh b notifications [slug...]`.

- `osascript` posts as Script Editor. A new banner replaces the one before it, which moves to Notification Center.
- A banner that still slides in ignores a close, so the feature tries again.
- Notification Center is open when its window has `widget-editor-button`.
- macOS keeps a clicked banner on screen for a moment, also after a real click.
