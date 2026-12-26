# Keyboard

Run `verification/scripts/input/verify.sh b keyboard [slug...]`.

- `ui.m` posts at the HID level, so the shared tap and system shortcuts both see the keys.
- An action keeps answering its hotkey while its menu row is off. Clear the hotkey too before checking that nothing happens.
- Spotlight runs as `com.apple.campo` ("Siri AI") or `com.apple.Spotlight`, window layer 23. The search field's placeholder names the tab. On a fresh Mac the clipboard tab first asks for permission.
- The inspector infers owners from message counts, so it needs about two seconds between Detect and the press.
- `hyper-key`: the VM proves the remap, the added modifiers and the repair after a crash with posted F18 events. A real Caps Lock press needs hardware.
- `volume-key-steps`: `ui media <code> [alt]` posts the key and `ui volume` reads CoreAudio in 64ths. The VM's sound device has a real volume.
- `caps-lock-delay` gets no evidence. `caps-lock-setting` proves the macOS setting after enable, the wake notice, a relaunch and disable; after a guest restart, `caps-lock-restarted` proves it is gone. The guest cannot sleep, so the wake notice is posted inside the app. That Caps Lock then engages at once needs a real keyboard.
- Hardware only: `caps-lock-delay`, `brightness-key-steps`, `keyboard-brightness-up`, `keyboard-brightness-down`. The guest has no display that accepts a brightness and no keyboard backlight.

## Hardware session, 25 December, MacBook Air M2, macOS 27.2.1

Seen by the owner. "Logged" means a separate program read the value.

- `volume-key-steps`, `brightness-key-steps`: quarter steps (1/64) and the full step with Option (1/16), logged. Half steps not confirmed.
- `trackpad-volume`: slides on both sides, and only with Shift when that option is on.
- `trackpad-brightness`: slides on both sides. A five-finger swipe changes it, but macOS reacts to the same swipe.
- `keyboard-brightness-up` and `-down`: 10% steps, and native steps of 1/16 with the option on, logged. macOS shows no indicator for the native step. Open.
- `trackpad-middle-click`: with "drag with three fingers" on in macOS, a left click follows about half a second after every tap and collides with the middle click (12 of 12 taps logged). Nitfix now drops that click; try it again on the MacBook.
- `caps-lock-delay`: every quick tap changes the light. Not tried after sleep.
- `function-keys-toggle`: F1 changes the brightness in one state only, and the check mark follows.
