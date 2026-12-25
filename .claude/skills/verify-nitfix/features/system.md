# Toggles, Apple apps and system

`verification/scripts/toggles/run.sh [slug...]` gives each action a hotkey and presses it. Helpers are in `verification/scripts/system/guest.py`. Four to nine slugs fit in one lease.

After you have looked at the results and the screenshots, write the evidence on the host:

```sh
verification/scripts/system/evidence.py toggles verification/scripts/toggles/run.py <slug>...
```

## Gotchas

- Ask macOS for the state, not the setting Nitfix wrote: the Dock for hot corners, `ioreg` for function keys, MediaAccessibility for grayscale.
- Screenshots do not show the grayscale filter.
- The VM cannot prove anything about Full Disk Access. SIP is off there, so macOS does not enforce it: with every grant denied, protected files stay readable and `nitfixctl permissions` still says granted.
- Accessibility is enforced in the VM. `lib/without-accessibility.sh <script> [args]` runs a script while Nitfix lacks it and gives it back.
- Hot corners need a real push: many small pointer steps into the corner. Mission Control is up when WindowManager has a "Spaces Bar" window.
- Text drags: macOS 27.3 lifts selected text while the button rests, even without movement. After such a drag TextEdit can hang, also with Nitfix off, and the drag survives killing TextEdit. A click elsewhere clears it. `block-text-drag` is tried with several hold times.
- Desktop widgets: look for Notification Center windows below layer 0. They hide and come back in about a second.
- Displays asleep: ask `CGDisplayIsAsleep`. The virtual display does sleep.
- Mail: `lib/guest.sh mail/copy-link.py` uses the mail server of `lib/mail_account.py`. New messages stay invisible until Mail Categories is off. Click messages; selecting them with AppleScript is not reliable.
- The hidden accent color applies after "Use color", and only to apps that open later.
- Notes shows a welcome sheet the first time. Its links ask to turn on iCloud.

## Not provable in the VM

`docs/hardware-session.md` lists what a person has to try at a real Mac, also for Full Disk Access. Keep it in step with `lane = "hardware"` in the catalog.

- Night Shift, True Tone, Low Power Mode: no such hardware.
- iPhone notifications: the switch is there, but without a paired iPhone macOS drops the change when System Settings closes, also when a person clicks it.
- Hide My Email, Private Relay: need a signed-in Apple Account. Without one, Settings opens the sign-in page.
- TextEdit blank document: needs a Mac signed in to iCloud. In the VM TextEdit starts blank even when its open panel is asked for with `NSShowAppCentricOpenPanelInsteadOfUntitledFile`.

## Restore after a crash, and app state

- `system/crash-restore.sh` kills Nitfix with SIGKILL while `block-text-drag` holds a macOS setting, starts it again without Accessibility and checks that the setting is back.
- `system/hidden-app.sh` times the system call behind `App::hidden`. The slowest of 12 changes took 0.034 s.
- A tap port that macOS closes is covered by unit tests only.

## Night Shift

- On a Mac Studio, `nitfixctl run night-shift-toggle` turned Night Shift on and off, read by a separate program, and kept the schedule. The screen was locked, so nobody saw the color change and the menu was not used. The row stays unverified until someone picks it from the menu and sees the display change.

## Hide My Email and Private Relay

- Seen on a Mac signed in to iCloud (macOS 27.3): Apple's link for Hide My Email stops at the iCloud page. Nitfix has to press the button there, which needs Accessibility, so the catalog declares it. The press itself is not proven yet.
- The link for Private Relay opens a sheet on its own. Its heading was not read, so the row stays unverified.
