# Services

Run `verification/scripts/run.sh <lane> services/finder-services.py [slug…]`. Text services and Open in Terminal are in `finder-menu/open-elsewhere.py`.

- **Reach:** select files in Finder, then Finder > Services in the menu bar or Services in the context menu. For Open URLs and Copy URLs, select text in TextEdit and use TextEdit > Services.
- **Drive:** `drive.service(title, paths)`.

Gotchas:
- macOS reads the list from Info.plist, so all services show even when they are off. Clicking one that is off shows an alert with Open Settings, and nothing else happens. `services/service-off.py` checks this.
- The menu is taller than the VM screen. The driver scrolls, because a click on the bottom row hits the scroll arrow.
