# Pointer

Run `verification/scripts/input/verify.sh b pointer [slug...]`.

- `CGCursorIsVisible` tells whether the pointer shows. TextEdit hides it while typing, so quit TextEdit before looking.
- macOS sends mouse-moved events without movement when windows change below the pointer.
- `center-pointer-on-wake` runs only when named. It locks the guest with Control+Command+Q; typing the password at the lock screen does not work yet, and the script then restarts the guest.
- Hardware only: `trackpad-middle-click`, `trackpad-volume`, `trackpad-brightness`.
