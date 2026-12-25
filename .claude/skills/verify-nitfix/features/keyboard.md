# Keyboard

Run `verification/scripts/input/verify.sh b keyboard [slug...]`.

- `ui.m` posts at the HID level, so the shared tap and system shortcuts both see the keys.
- An action keeps answering its hotkey while its menu row is off. Clear the hotkey too before checking that nothing happens.
- Spotlight runs as `com.apple.campo` ("Siri AI") or `com.apple.Spotlight`, window layer 23. The search field's placeholder names the tab. On a fresh Mac the clipboard tab first asks for permission.
- The inspector infers owners from message counts, so it needs about two seconds between Detect and the press.
- `hyper-key`: the VM proves the remap, the added modifiers and the repair after a crash with posted F18 events. Real Caps Lock presses need hardware.
- Hardware only: `hyper-key`, `caps-lock-delay`, `volume-key-steps`, `brightness-key-steps`, `keyboard-brightness-up`, `keyboard-brightness-down`.

## Hardware session, 25 December, MacBook Air M2, macOS 27.2.1

Seen by the owner. "Logged" means a separate program read the value.

- `volume-key-steps`: quarter steps and the full step with Option, logged. Half steps not tried.
- `trackpad-volume`, `trackpad-brightness`: one-finger slides on both sides, logged. Shift and slides with more fingers not tried.
- `brightness-key-steps`: seen, but the first log shows no change of the brightness. Read the log of the second try.
- `keyboard-brightness-up` and `-down`: the light changes, but with the option on no indicator shows. Bug.
- `trackpad-middle-click`: a tap with three and with four fingers does nothing. Bug. "Drag with three fingers" was on in macOS.
- `caps-lock-delay`: every quick tap changes the light. Not tried after sleep.
- `function-keys-toggle`: F1 changes the brightness in one state only, and the check mark follows.
