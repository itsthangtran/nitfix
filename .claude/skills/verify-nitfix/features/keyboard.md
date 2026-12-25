# Keyboard

Run `verification/scripts/input/verify.sh b keyboard [slug...]`.

- `ui.m` posts at the HID level, so the shared tap and system shortcuts both see the keys.
- An action keeps answering its hotkey while its menu row is off. Clear the hotkey too before checking that nothing happens.
- Spotlight runs as `com.apple.campo` ("Siri AI") or `com.apple.Spotlight`, window layer 23. The search field's placeholder names the tab. On a fresh Mac the clipboard tab first asks for permission.
- The inspector infers owners from message counts, so it needs about two seconds between Detect and the press.
- `hyper-key`: the VM proves the remap, the added modifiers and the repair after a crash with posted F18 events. Real Caps Lock presses need hardware.
- Hardware only: `hyper-key`, `caps-lock-delay`, `volume-key-steps`, `brightness-key-steps`, `keyboard-brightness-up`, `keyboard-brightness-down`.
