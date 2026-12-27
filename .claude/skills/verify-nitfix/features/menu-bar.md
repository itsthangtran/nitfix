# Menu bar actions and restored settings

`verification/scripts/run.sh b menu-bar/actions.py [slug...]` clicks Keep the Mac awake, Clear all notifications and Show desktop icons in the menu. Look at its screenshots before you keep the evidence.

- `keep-awake` shows in `pmset -g assertions`.
- `osascript` posts notifications as Script Editor. A new banner replaces the one before it, which moves to Notification Center.
- A banner that still slides in ignores a close, so the feature tries again.
- Notification Center is open when its window has `widget-editor-button`.
- The desktop icon settings say what macOS was told. Only the screenshots show whether the icons are gone.

## Cleaning mode and Cat mode

`verification/scripts/run.sh b menu-bar/lock.py [slug...]` starts each mode, sends every kind of input and listens behind Nitfix for what still gets through. The VM has no trackpad, so its trackpad events are empty ones; try real swipes on a MacBook.

- Anything that asks for a password ends the lock, also the question of `lldb` for developer access.
- A stuck main thread cannot close the black windows, so the app ends itself five seconds after the lock.
- The menu bar icon needs a moment after a start before it takes clicks.

## Settings that must come back

`tools/vm.sh lease b verification/scripts/lib/guest.sh shell/closing.py [check...]` closes, quits and kills Nitfix. The only setting a feature changes for as long as it is on is `show-thumbnail` of `com.apple.screencapture`, for a person who had the thumbnail off. The kill is followed by a start without Accessibility, which macOS enforces in the VM.

`verification/scripts/shell/session-end.sh a logout` (or `restart`) ends the session with every fix on. It deletes the lane afterwards.

- Hidden desktop icons are the person's choice, so they stay hidden after a quit or a crash.
- The first click on a menu bar icon right after Finder starts opens no menu. The next one does.
- With the guard on, Shift+Command+Q quits the app in front, so it does not log out.
