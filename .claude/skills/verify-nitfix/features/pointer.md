# Pointer

Run `verification/scripts/input/verify.sh b pointer [slug...]`.

- `CGCursorIsVisible` tells whether the pointer shows. TextEdit hides it while typing, so quit TextEdit before looking.
- macOS sends mouse-moved events without movement when windows change below the pointer.
- `center-pointer-on-wake` runs only when named. It locks the guest with Control+Command+Q; typing the password at the lock screen does not work yet, and the script then restarts the guest.
- `trackpad-middle-click`, `trackpad-volume`: `load_stand_in` starts the app with `verification/scripts/input/stand-in.m` loaded, which answers for the private trackpad functions and sends finger frames written to a pipe. The product has no test entry point. The frames are made up, so real finger noise and macOS's own swipe gestures need a trackpad.
- Hardware only: `trackpad-brightness`; the guest's display accepts no brightness.
