# Toggles, Apple apps and system

`verification/scripts/toggles/run.sh [slug...]` gives each action a hotkey and presses it. Helpers are in `verification/scripts/system/guest.py`. Four to nine slugs fit in one lease.

After you have looked at the results and the screenshots, write the evidence on the host:

```sh
verification/scripts/system/evidence.py toggles verification/scripts/toggles/run.py <slug>...
```

## Gotchas

- Ask macOS for the state, not the setting Nitfix wrote: the Dock for hot corners, `ioreg` for function keys, MediaAccessibility for grayscale.
- Screenshots do not show the grayscale filter.
- Hot corners need a real push: many small pointer steps into the corner. Mission Control is up when WindowManager has a "Spaces Bar" window.
- `NSDragAndDropTextDelay` has no effect on TextEdit in macOS 27.3. Prove `block-text-drag` with a real drag of selected text, held for 0.3 seconds first.
- The hidden accent color applies after "Use color", and only to apps that open later.
- Notes shows a welcome sheet the first time. Its links ask to turn on iCloud.

## Not provable in the VM

- Night Shift, True Tone, Low Power Mode: no such hardware.
- Sleep displays: the virtual display never sleeps.
- iPhone notifications: needs a paired iPhone.
- Hide My Email, Private Relay: without an Apple Account, Settings opens the sign-in page.
- TextEdit blank document: without iCloud, TextEdit starts with a blank document anyway.
- Desktop widgets: the image has no widget on its desktop.
