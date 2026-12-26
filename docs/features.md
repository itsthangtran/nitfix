# Features

Written by `cargo xtask status`. Verified means the feature was watched working in the running app and the evidence was recorded. Simulated means the same, but a stand-in took the place of a device, such as a posted key for a real one.

23 of 23 verified, 2 of them simulated.

| Feature | What it does | Group | Kind | Status |
| --- | --- | --- | --- | --- |
| Cut and paste files | Command+X in Finder cuts files, and Command+V moves them to the open folder. They stay where they are until you paste. | fixes | behavior | [Verified](../verification/evidence/finder-cut-paste.json) |
| New text file with Option+N | Option+N in Finder makes an empty text file and lets you type its name. | fixes | behavior | [Verified](../verification/evidence/option-n-new-file.json) |
| Prevent accidental Command+Q | One press of Command+Q does nothing. Hold it, press Q twice, or press Shift+Command+Q to quit. | fixes | behavior | [Verified](../verification/evidence/guard-command-q.json) |
| Hide an app from the Dock | Clicking the Dock icon of the app you are using hides it. Clicking again brings it back. | fixes | behavior | [Verified](../verification/evidence/dock-click-active-app.json) |
| Bring back minimized windows | When you switch to an app and all its windows are minimized, they come back from the Dock. | fixes | behavior | [Verified](../verification/evidence/unminimize-on-activate.json) |
| Stop Music from opening | The play key no longer opens Music. Opening Music yourself still works. | fixes | behavior | [Verified, simulated](../verification/evidence/block-music-launch.json) |
| Quit apps with their last window | Closing the last window of an app also quits the app. Menu bar apps keep running. | fixes | behavior | [Verified](../verification/evidence/quit-on-last-window.json) |
| Green button fills the screen | The green button makes a window as large as the screen instead of moving it to a new Space. Click again for the old size, or hold Option for full screen. | fixes | behavior | [Verified](../verification/evidence/green-button-fill.json) |
| Copy new screenshots | Every screenshot you save is also on the clipboard, ready to paste. | fixes | behavior | [Verified](../verification/evidence/screenshot-copy.json) |
| Open new screenshots for markup | The screenshot opens with the drawing tools of macOS right after you take it. | fixes | behavior | [Verified](../verification/evidence/screenshot-auto-preview.json) |
| Copy text from the screen | Drag over a part of the screen to copy the text in it. | screen capture | action | [Verified](../verification/evidence/capture-text.json) |
| Scan a code on the screen | Drag over a QR code or barcode to copy what it says. | screen capture | action | [Verified](../verification/evidence/scan-code-screen.json) |
| Pick a color | Click any point of the screen to copy its color as Hex, RGB or OKLCH. | screen capture | action | [Verified](../verification/evidence/pick-color.json) |
| Keep the Mac awake | Stops this Mac from going to sleep until you choose it again. Closing the lid still puts it to sleep. | menu bar | action | [Verified](../verification/evidence/keep-awake.json) |
| Mute the microphone | Turns off the microphone that this Mac uses now, and on again. It stays off when you quit Nitfix. | menu bar | action | [Verified, simulated](../verification/evidence/toggle-mic-mute.json) |
| Next sound output | Switches to the next speaker or headphones. | menu bar | action | [Verified](../verification/evidence/cycle-audio-output.json) |
| Clear all notifications | Empties Notification Center and dismisses the banners on the screen. | menu bar | action | [Verified](../verification/evidence/clear-all-notifications.json) |
| Eject all disks | Ejects every external disk. | menu bar | action | [Verified](../verification/evidence/eject-all-disks.json) |
| Show desktop icons | Hides or shows the files on the desktop. They stay hidden until you choose it again. | menu bar | action | [Verified](../verification/evidence/desktop-icons-toggle.json) |
| Open in Terminal | Opens a folder in your terminal app. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.open-in-terminal.json) |
| Open in a code editor | Opens files and folders in the code editor on this Mac, or in apps you choose. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.open-in-app.json) |
| Copy path | Copies where the selected files are, one per line. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.copy-path.json) |
| New text file | Makes an empty text file in the open folder and lets you type its name. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.new-text-file.json) |
