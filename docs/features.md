# Features

Written by `cargo xtask status`. Verified means the feature was watched working in the running app and the evidence was recorded. Simulated means the same, but a stand-in took the place of a device, such as a posted key for a real one.

267 of 296 verified, 5 of them simulated.

| Feature | What it does | Group | Kind | Status |
| --- | --- | --- | --- | --- |
| Cut and paste files | In Finder and ForkLift, Command+X marks files by sending Copy, and the next Command+V runs the native Option+Command+V move. Files stay put until pasted. | finder | behavior | [Verified](../verification/evidence/finder-cut-paste.json) |
| Open files with Return | In Finder, Return opens the selection; Shift+Return or F2 renames it instead. | finder | behavior | [Verified](../verification/evidence/open-with-return.json) |
| Reopen a closed Finder tab | Shift+Command+T in Finder restores the last tab closed with Command+W, placing it at the end of the tab bar. | finder | behavior | [Verified](../verification/evidence/reopen-closed-tab.json) |
| New text file with Option+N | Option+N in Finder creates an empty text file and starts renaming it. Options set the shortcut, default extension, and an app that opens the file after naming. | finder | behavior | [Verified](../verification/evidence/option-n-new-file.json) |
| Delete key moves files to Trash | Delete or Backspace alone trashes the Finder selection, on the desktop too. Cannot be on together with Delete key navigation. | finder | behavior | [Verified](../verification/evidence/delete-key-trash.json) |
| Delete key goes back | Delete goes back in Finder and highlights the folder just left; Shift+Delete goes forward. Cannot be on together with Delete key to Trash. | finder | behavior | [Verified](../verification/evidence/delete-key-back.json) |
| Paste clipboard content as a file | Command+V in Finder or on the desktop saves a copied image (PNG or JPEG) or plain text (text or Markdown) as a file, optionally named by Apple Intelligence. Copied files paste normally. | finder | behavior | Not verified |
| Escape goes to the parent folder | Esc in Finder acts like Command+Up, but keeps its normal job for Quick Look, renaming, searching, and dragging. | finder | behavior | [Verified](../verification/evidence/escape-to-parent.json) |
| Middle-click sidebar items into tabs | Middle-clicking a folder in the Finder sidebar opens it in a new tab. | finder | behavior | [Verified](../verification/evidence/sidebar-middle-click-tab.json) |
| Fit column view widths automatically | Keeps Finder column view columns wide enough for the longest filename as folders are browsed. Best effort in synced folders and narrow windows. | finder | behavior | [Verified](../verification/evidence/auto-column-width.json) |
| Fit column widths once | A keyboard shortcut widens all columns in the front column view window to fit filenames. Choices include Control+A; unavailable while automatic fitting is on. | finder | action | [Verified](../verification/evidence/fit-columns-now.json) |
| Invert the Finder selection | A shortcut (Control+I, Option+I, or Option+Shift+I) selects everything unselected in the front Finder window and deselects the rest. | finder | action | [Verified](../verification/evidence/invert-finder-selection.json) |
| Move selection with a shortcut | A shortcut such as Shift+Command+M opens a folder picker and moves the selected Finder items there. Across volumes it copies, then trashes the originals. | finder | action | [Verified](../verification/evidence/move-selection-to.json) |
| Copy selection with a shortcut | A shortcut opens a folder picker and copies the selected Finder items there, leaving the originals in place. | finder | action | [Verified](../verification/evidence/copy-selection-to.json) |
| Open a window when Finder activates | Switching to Finder, for example with Command+Tab, opens a new window if it has none. | finder | behavior | [Verified](../verification/evidence/finder-new-window-on-activate.json) |
| Command+Q closes Finder windows | Command+Q in Finder, including Q on Finder in the app switcher, closes all Finder windows and returns to the previous app. | finder | behavior | [Verified](../verification/evidence/command-q-closes-finder.json) |
| Change the Finder Dock icon click | Options: system default, new window when Finder is already focused, always a new window, or open another file manager (Shift+click still opens Finder). | finder | behavior | [Verified](../verification/evidence/finder-dock-click.json) |
| Always show hidden files | Sets Finder to show hidden files, restarting Finder; turning it off restores the earlier setting. | finder | behavior | [Verified](../verification/evidence/show-hidden-files.json) |
| Show or hide Finder | A global shortcut brings Finder forward, opening a window if needed, and hides Finder when pressed again while it is frontmost. | finder | action | [Verified](../verification/evidence/toggle-finder.json) |
| Add Finder sidebar spacers | Creates an invisibly named spacer folder to drag between sidebar favorites to group them. Its folder icon remains visible. | finder | action | [Verified](../verification/evidence/finder-sidebar-spacers.json) |
| Focus a window by scrolling it | Scrolling over a normal window of another app raises and focuses it. Scrolling with any modifier held leaves focus unchanged. | windows | behavior | [Verified](../verification/evidence/focus-on-scroll.json) |
| Close windows in Mission Control | While Mission Control is open, Command+W or a right-click (default) closes the hovered window. Right and middle click can each be set to close, minimize, quit, or hide. | windows | behavior | [Verified](../verification/evidence/mission-control-close.json) |
| Minimize windows in Mission Control | Command+M over a window in Mission Control minimizes it without leaving Mission Control. | windows | behavior | [Verified](../verification/evidence/mission-control-minimize.json) |
| Quit apps in Mission Control | Command+Q over a window in Mission Control quits its app without leaving Mission Control. | windows | behavior | [Verified](../verification/evidence/mission-control-quit.json) |
| Hide apps in Mission Control | Command+H over a window in Mission Control hides its app without leaving Mission Control. | windows | behavior | [Verified](../verification/evidence/mission-control-hide.json) |
| Arrow keys in Mission Control | Arrow keys move the highlight between windows in Mission Control and Return brings the highlighted window forward. | windows | behavior | [Verified](../verification/evidence/mission-control-arrows.json) |
| Close a Space by right-clicking | Right-clicking a Space thumbnail in the Mission Control bar removes that Space. | windows | behavior | [Verified](../verification/evidence/mission-control-close-space.json) |
| Restore minimized windows on activation | When an app activates: unminimize all, all only if all are minimized, or one only if all are minimized. Not across Spaces or fullscreen; Finder stays put if activated by another app quitting or hiding. | windows | behavior | [Verified](../verification/evidence/unminimize-on-activate.json) |
| Prevent accidental Command+W | A single Command+W is ignored. Close with Shift+Command+W, W twice while holding Command, or a timed hold with a visual timer. Applies only to apps you include. | windows | behavior | [Verified](../verification/evidence/guard-command-w.json) |
| Green button fills the window | Clicking the green button fills the screen and clicking again restores the size; Option+click goes fullscreen. Needs Displays have separate Spaces. | windows | behavior | [Verified](../verification/evidence/green-button-fill.json) |
| Yellow button hides the app | Clicking the yellow button hides the app instead of minimizing; Option+click minimizes as usual. | windows | behavior | [Verified](../verification/evidence/yellow-button-hide.json) |
| Quit apps with their last window | Closing the last window with the red button or Command+W quits the app. Menu bar apps and fullscreen red button are exempt; options: excluded apps, or quit only on right-clicking the button. | windows | behavior | [Verified](../verification/evidence/quit-on-last-window.json) |
| Block the red button for chosen apps | In selected apps the red close button does nothing; Option+click closes the window. | windows | behavior | [Verified](../verification/evidence/red-button-block.json) |
| Red button hides chosen apps | In selected apps, the red button on the last window hides the app instead; other windows close normally, and Option+click closes. | windows | behavior | [Verified](../verification/evidence/red-button-hide.json) |
| Hide all windows | Hides every app, including Finder, from a shortcut or the menu. | windows | action | [Verified](../verification/evidence/hide-all-windows.json) |
| Isolate the front window | Hides all other apps and minimizes the current app's other windows, leaving only the front window. Available from the menu and a shortcut. | windows | action | [Verified](../verification/evidence/isolate-window.json) |
| Minimize all windows | Minimizes every window of all apps in the current Space, from a shortcut or the menu. | windows | action | [Verified](../verification/evidence/minimize-all-windows.json) |
| Minimize all but the front window | Minimizes every window in the current Space except the frontmost one, from a shortcut or the menu. | windows | action | [Verified](../verification/evidence/minimize-all-except-front.json) |
| Minimize the app's other windows | Minimizes all windows of the active app except its frontmost one, from a shortcut or the menu. | windows | action | [Verified](../verification/evidence/minimize-app-except-front.json) |
| Restore all minimized windows | Unminimizes the windows of every app, from a shortcut or the menu. | windows | action | [Verified](../verification/evidence/unminimize-all-windows.json) |
| Restore the app's minimized windows | Unminimizes all windows of the active app, from a shortcut or the menu. | windows | action | [Verified](../verification/evidence/unminimize-app-windows.json) |
| Restore one window of the app | Unminimizes only the first minimized window of the active app, from a shortcut or the menu. | windows | action | [Verified](../verification/evidence/unminimize-app-first-window.json) |
| Show the desktop | A menu action that moves windows aside to reveal the desktop. | windows | action | [Verified](../verification/evidence/show-desktop.json) |
| Switch to the next Space instantly | A shortcut jumps to the next Space without the slide animation, falling back to the system shortcut if that fails. | windows | action | [Verified](../verification/evidence/next-space.json) |
| Switch to the previous Space instantly | A shortcut jumps to the previous Space without the slide animation, falling back to the system shortcut if that fails. | windows | action | [Verified](../verification/evidence/previous-space.json) |
| Poof animation on window close | Plays the classic poof cloud where the red close button was clicked. | windows | behavior | [Verified](../verification/evidence/close-poof.json) |
| Click the Dock icon of the active app | Clicking the active app's icon hides it, minimizes its windows, or cycles its windows in the current Space (option). Option to unminimize all windows, not one, when clicking a minimized app. | dock | behavior | [Verified](../verification/evidence/dock-click-active-app.json) |
| Middle-click Dock apps | Middle-click a running app to quit, hide, minimize, or cycle its windows (option). With quit selected, Option+middle-click force quits. | dock | behavior | [Verified](../verification/evidence/dock-middle-click.json) |
| Swipe down on a Dock icon | The system App Exposé swipe over any running app's Dock icon shows that app's windows, not the frontmost app's. | dock | behavior | [Verified](../verification/evidence/dock-swipe-expose.json) |
| Keep the Dock from appearing at the edge | Pointer at the screen edge no longer reveals the Dock. Turns on auto-hide and restores the earlier setting when disabled; fullscreen is unaffected. | dock | behavior | [Verified](../verification/evidence/dock-block-edge-reveal.json) |
| Shift+click a Dock app for a new window | Shift+click on a running app activates it and sends Command+N. Apps that are not running launch normally. | dock | behavior | [Verified](../verification/evidence/dock-shift-click-window.json) |
| Show the hidden Dock without delay | Changes the delay before an auto-hidden Dock appears, including none, and restores it when disabled. Fullscreen is unaffected. | dock | behavior | [Verified](../verification/evidence/dock-no-delay.json) |
| Dock folders open in Finder | Clicking a Dock folder reveals it in Finder. Right-click still shows contents, Option+right-click the Dock menu; smart folders are not revealed. | dock | behavior | [Verified](../verification/evidence/dock-folder-opens-finder.json) |
| Add Dock spacers | Adds a regular or small spacer tile to the apps section or the Trash section of the Dock. | dock | action | [Verified](../verification/evidence/dock-spacers.json) |
| Quit or hide inactive apps | Per-app rules quit or hide after 1 min to 24 h (default 3) out of focus. Pauses while the camera is on, the screen is captured, or the app uses the mic unless the rule ignores this. Skips the active and menu bar apps. | apps | behavior | Not verified |
| Prevent accidental Command+Q | A single Command+Q is ignored. Quit with Shift+Command+Q, Q twice while holding Command, or holding Command+Q. All apps or an include/exclude list; not applied in the app switcher. | apps | behavior | [Verified](../verification/evidence/guard-command-q.json) |
| Launch apps with shortcuts | Global shortcuts per chosen app open or focus it; pressing again while frontmost hides it and returns to the previous app. | apps | action | [Verified](../verification/evidence/app-launch-hotkeys.json) |
| Export app settings | Saves the UserDefaults of chosen or all apps as .app-settings property lists in Downloads (export all uses a timestamped folder). | apps | action | [Verified](../verification/evidence/export-app-settings.json) |
| Import app settings | Opening or choosing an .app-settings file confirms, then replaces that app's settings and puts a backup of the old ones in the Trash. | apps | action | [Verified](../verification/evidence/import-app-settings.json) |
| Show or hide Terminal | A global shortcut opens or focuses Terminal, creating a window if needed, and pressing again hides it and returns to the previous app. | apps | action | [Verified](../verification/evidence/toggle-terminal.json) |
| Offer to install apps from DMGs | When a disk image with an app mounts, offer to copy it to Applications (replacing), eject, then optionally trash the DMG and open the app. Installer packages are only opened. | apps | behavior | [Verified](../verification/evidence/dmg-install-offer.json) |
| Accept DMG licenses automatically | Off by default. Accepts the license shown before a disk image mounts, not installer or in-app agreements; works without the install offer. | apps | behavior | [Verified](../verification/evidence/dmg-accept-license.json) |
| Quit all apps | Menu action and shortcut that quits regular apps normally (unsaved prompts appear) and closes Finder windows. Menu bar apps and excluded apps stay. | apps | action | [Verified](../verification/evidence/quit-all-apps.json) |
| Quit all apps but the front one | Menu action and shortcut that quits all regular apps except the frontmost, keeping excluded and menu bar apps. | apps | action | [Verified](../verification/evidence/quit-all-except-front.json) |
| Reset an app's privacy permissions | Choose an app and reset all its TCC permissions (not Local Network); a running app is quit and reopened. | apps | action | [Verified](../verification/evidence/reset-app-permissions.json) |
| Caps Lock as Hyper key | Holding Caps Lock acts as Control+Option+Shift+Command. A tap does nothing, and Caps Lock cannot be used normally while enabled. | keyboard | behavior | [Verified, simulated](../verification/evidence/hyper-key.json) |
| Play sounds for shortcuts | Plays a chosen sound when a configured key combination is pressed, without consuming it. Settings can preview and stop each sound. | keyboard | behavior | [Verified](../verification/evidence/shortcut-sounds.json) |
| Disable the app switcher | Command+Tab no longer opens the macOS app switcher. | keyboard | behavior | [Verified](../verification/evidence/disable-command-tab.json) |
| Remove the Caps Lock delay | Caps Lock engages immediately. Reapplied at launch and after wake; the normal delay returns after a restart once disabled. | keyboard | behavior | [Verified, simulated](../verification/evidence/caps-lock-delay.json) |
| Finer volume key steps | Volume keys move in half or quarter steps; Option gives a full step. Some third-party keyboards may not work. | keyboard | behavior | [Verified, simulated](../verification/evidence/volume-key-steps.json) |
| Finer brightness key steps | Brightness keys move in half or quarter steps; Option gives a full step. Some third-party keyboards may not work. | keyboard | behavior | Not verified |
| Open Spotlight on Apps | A custom shortcut opens Spotlight directly on the Apps tab. | keyboard | action | [Verified](../verification/evidence/spotlight-apps.json) |
| Open Spotlight on Files | A custom shortcut opens Spotlight directly on the Files tab. | keyboard | action | [Verified](../verification/evidence/spotlight-files.json) |
| Open Spotlight on Actions | A custom shortcut opens Spotlight directly on the Actions tab. | keyboard | action | [Verified](../verification/evidence/spotlight-actions.json) |
| Open Spotlight clipboard history | A custom shortcut opens Spotlight directly on the system clipboard history. | keyboard | action | [Verified](../verification/evidence/spotlight-clipboard.json) |
| Raise keyboard brightness | A shortcut raises the built-in MacBook keyboard backlight 10%, or one native step when the on-screen indicator option is on. | keyboard | action | Not verified |
| Lower keyboard brightness | A shortcut lowers the built-in MacBook keyboard backlight 10%, or one native step when the on-screen indicator option is on. | keyboard | action | Not verified |
| Inspect who owns a shortcut | Press Detect, then a combination: lists enabled system shortcuts and apps likely registered for or tapping it, with stated limits and possible false positives. Right-click an app to reveal it or copy its path or bundle id. | keyboard | action | [Verified](../verification/evidence/shortcut-inspector.json) |
| Copy text from the screen | Drag a screen region and its recognized text is copied, from the menu or a shortcut. | screen capture | action | [Verified](../verification/evidence/capture-text.json) |
| Translate text on the screen | Drag a region; recognized text is shown translated in a popover under the menu bar icon, with a button to copy the translation. | screen capture | action | [Verified](../verification/evidence/capture-translate.json) |
| Scan codes on the screen | Drag a region and copy the contents of every QR code or barcode found in it. | screen capture | action | [Verified](../verification/evidence/scan-code-screen.json) |
| Scan codes in the clipboard image | Reads all QR codes and barcodes from the image on the clipboard and copies their contents. | screen capture | action | [Verified](../verification/evidence/scan-code-clipboard.json) |
| Pick a screen color | Menu action and shortcut that samples a pixel and copies it as Hex, RGB, or OKLCH (setting). | screen capture | action | [Verified](../verification/evidence/pick-color.json) |
| Name screenshots with AI | On-device AI renames new screenshots and adds a Spotlight description and source app keyword. Options: three name styles, date at start or end. Keeps manual renames, numbers clashes; also CleanShot X in the same folder. | screenshots | behavior | Not verified |
| Copy new screenshots to clipboard | Each newly saved screenshot is also copied, not on later renames. Works with the system tool and CleanShot X saving to the same folder, with custom names. | screenshots | behavior | [Verified](../verification/evidence/screenshot-copy.json) |
| Show markup tools in preview | The system screenshot preview window opens with drawing and annotation tools showing. | screenshots | behavior | [Verified](../verification/evidence/screenshot-markup-tools.json) |
| Open the screenshot preview automatically | After each capture saved to a folder, the system markup preview opens without clicking the thumbnail. | screenshots | behavior | [Verified](../verification/evidence/screenshot-auto-preview.json) |
| Show the pointer in screenshots | Sets whether system screenshots include the mouse pointer. | screenshots | behavior | [Verified](../verification/evidence/screenshot-pointer.json) |
| Archive old screenshots | Moves screenshots older than N days since being added (default 30) to a chosen folder. Includes third-party tools saving there; files tagged Nitfix Ignore stay. | screenshots | behavior | [Verified](../verification/evidence/screenshot-archive.json) |
| Open the latest screenshot | From a shortcut or the menu, opens the newest screenshot in markup, Quick Look, or a chosen app. | screenshots | action | [Verified](../verification/evidence/open-latest-screenshot.json) |
| Stop Music from opening | Quits Music as it launches, by default only when a media key caused it; otherwise always, except when Shift is held. Can launch another app instead. | audio | behavior | Not verified |
| Send media keys to one app | Play/pause and track keys always control Music, Podcasts, or Spotify (only installed ones listed), opening it in the background if needed. | audio | behavior | Not verified |
| Mute Quick Look videos | Videos previewed with Space in Finder play muted while other Mac audio is unchanged. | audio | behavior | [Verified](../verification/evidence/quicklook-mute.json) |
| Limit volume after wake | On wake and unlock, lowers output volume to a chosen maximum if higher. Never raises or unmutes. | audio | behavior | [Verified](../verification/evidence/volume-limit-wake.json) |
| Show inputs in the Sound menu | The menu bar Sound menu lists input devices along with outputs. | audio | behavior | [Verified](../verification/evidence/sound-menu-inputs.json) |
| Show the Sound icon by mute state | The menu bar Sound icon appears only while muted, or only while unmuted (option). | audio | behavior | [Verified](../verification/evidence/sound-icon-by-mute.json) |
| Mute the mic while typing | While the microphone is in use, typing mutes input and it unmutes shortly after typing stops. | audio | behavior | Not verified |
| Toggle sound mute | Mutes or unmutes output from a shortcut or the menu. | audio | action | [Verified](../verification/evidence/toggle-sound-mute.json) |
| Toggle microphone mute | Mutes or unmutes the default input from a shortcut or menu; a new request replaces a pending one. Options: menu bar state icon, sound effects, on-screen indicator. | audio | action | Not verified |
| Next audio output | Switches the default output to the next device, wrapping around, from a shortcut. | audio | action | [Verified](../verification/evidence/cycle-audio-output.json) |
| Next audio input | Switches the default input to the next device, wrapping around, from a shortcut. | audio | action | [Verified](../verification/evidence/cycle-audio-input.json) |
| Clear the clipboard automatically | Clears about one minute after the last copy (each copy restarts the timer) and whenever the Mac sleeps or locks. | clipboard | behavior | [Verified](../verification/evidence/auto-clear-clipboard.json) |
| Turn off Universal Clipboard | Stops clipboard sync with other Apple devices while keeping Handoff. The system setting persists without the app until turned off. | clipboard | behavior | Not verified |
| Clear the clipboard | Empties the clipboard from a shortcut or the menu. | clipboard | action | [Verified](../verification/evidence/clear-clipboard.json) |
| Cleaning mode | Blacks out screens and blocks keyboard, trackpad, and mouse until Command is pressed six times, under 2 s apart. Refuses to start during Secure Keyboard Entry and names the app. Cannot block the power button. | utilities | action | [Verified](../verification/evidence/cleaning-mode.json) |
| Cat mode | Blocks keyboard and mouse without blacking the screen until Command is pressed six times. Refuses to start during Secure Keyboard Entry. | utilities | action | [Verified](../verification/evidence/cat-mode.json) |
| Run shortcuts from the menu | Favorite Shortcuts appear in the menu or a submenu, optionally only while certain apps are frontmost. | utilities | action | [Verified](../verification/evidence/run-shortcuts-menu.json) |
| Keep the Mac awake | Toggle from the menu to block sleep, optionally keeping the display on; hold Option to use the opposite display choice once. Menu shows the mode; optional active icon. Lid close still sleeps. | utilities | action | [Verified](../verification/evidence/keep-awake.json) |
| Change the default browser | Sets the default browser from the menu without the system prompt; with browsers listed, Option+click opens one instead. Posts a distributed notification on change. | utilities | action | [Verified](../verification/evidence/default-browser.json) |
| Trackpad gesture for middle click | A 3, 4, or 5 finger tap or physical click (option) sends a middle click; all fingers must lift before the next one. | pointer | behavior | [Verified, simulated](../verification/evidence/trackpad-middle-click.json) |
| Change volume with trackpad gestures | Slide on a trackpad side or swipe with 3 to 5 fingers to change volume, with adjustable sensitivity; side slides can require Shift. | pointer | behavior | [Verified, simulated](../verification/evidence/trackpad-volume.json) |
| Change brightness with trackpad gestures | Slide on a trackpad side or swipe with 3 to 5 fingers to change display brightness, with adjustable sensitivity; side slides can require Shift. | pointer | behavior | Not verified |
| Center the pointer after wake | On wake and unlock, moves the pointer to the middle of the primary display. | pointer | behavior | [Verified](../verification/evidence/center-pointer-on-wake.json) |
| Hide the idle pointer | Hides the pointer after 1 to 30 s without movement; moving, dragging, or releasing a button shows it. | pointer | behavior | [Verified](../verification/evidence/hide-idle-pointer.json) |
| Center the pointer now | A shortcut moves the pointer to the middle of the primary display. | pointer | action | [Verified](../verification/evidence/center-pointer.json) |
| Hide or show the pointer | A shortcut hides the pointer until the mouse moves or the shortcut is pressed again. | pointer | action | [Verified](../verification/evidence/toggle-pointer.json) |
| Toggle the Passwords menu window | A shortcut opens or closes the Passwords menu bar window from any app; its menu bar item must be enabled. | menu bar | action | [Verified](../verification/evidence/toggle-passwords-window.json) |
| Toggle the Weather menu window | A shortcut opens or closes the Weather menu bar forecast; its menu bar item must be enabled. | menu bar | action | [Verified](../verification/evidence/toggle-weather-window.json) |
| Toggle the Now Playing window | A shortcut opens or closes the window of the Now Playing menu bar item. | menu bar | action | [Verified](../verification/evidence/toggle-now-playing-window.json) |
| Clear all notifications | From a shortcut or menu, briefly opens Notification Center and dismisses both old notifications and visible banners. | notifications | action | [Verified](../verification/evidence/clear-all-notifications.json) |
| Clear visible notifications | From a shortcut or menu, dismisses only the banners currently on screen. | notifications | action | [Verified](../verification/evidence/clear-visible-notifications.json) |
| Dismiss the top notification | A shortcut dismisses the newest visible notification. | notifications | action | [Verified](../verification/evidence/clear-top-notification.json) |
| Open the top notification | A shortcut clicks the newest visible notification. | notifications | action | [Verified](../verification/evidence/click-top-notification.json) |
| Dismiss automation notices | Automatically closes the Shortcuts banner saying your automation is running. | notifications | behavior | [Verified](../verification/evidence/dismiss-automation-notices.json) |
| Pick the AirDrop target automatically | When the AirDrop dialog appears, selects the device matching a configured name. | sharing | behavior | Not verified |
| Move received AirDrop files | Moves files arriving in Downloads via AirDrop to a chosen folder; Finder does not open for them. Items saved elsewhere, such as Photos, stay. | sharing | behavior | Not verified |
| Stop AirDrop opening Finder | Receiving via AirDrop no longer opens a Finder window or steals focus; the notification's Show in Finder button stops working. | sharing | behavior | Not verified |
| Trim the system Share menu | Checkboxes remove AirDrop, Mail, or Messages from the system Share menu, each disabled briefly while its setting is read or saved. Excluding AirDrop also breaks our AirDrop menu item, which says so. | sharing | behavior | [Verified](../verification/evidence/share-menu-exclude.json) |
| Archive old downloads | Moves local Downloads items added more than N days ago (default 30) to a chosen folder. Items tagged Nitfix Ignore stay. | files | behavior | [Verified](../verification/evidence/archive-downloads.json) |
| Open downloaded calendar files | Opens new .ics files in local and iCloud Downloads with the default app, then trashes them. Option to strip event alarms. | files | behavior | [Verified](../verification/evidence/open-ics-downloads.json) |
| Lowercase download extensions | Renames files in local and iCloud Drive Downloads so uppercase extensions like .JPG or .HEIC become lowercase. | files | behavior | [Verified](../verification/evidence/lowercase-extensions.json) |
| Eject all disks | From a shortcut or menu, ejects every ejectable disk except excluded ones, coping with Time Machine. | files | action | [Verified](../verification/evidence/eject-all-disks.json) |
| Empty the Trash | From a shortcut or menu, empties the Trash at once, or after confirmation if that option is on. | files | action | [Verified](../verification/evidence/empty-trash.json) |
| Toggle dark mode | Switches between light and dark appearance from a shortcut or menu. | toggles | action | [Verified](../verification/evidence/dark-mode-toggle.json) |
| Toggle Night Shift | Turns Night Shift on or off from a shortcut or menu. | toggles | action | [Verified](../verification/evidence/night-shift-toggle.json) |
| Toggle True Tone | Turns True Tone on or off; beeps when the display lacks support. | toggles | action | [Verified](../verification/evidence/true-tone-toggle.json) |
| Toggle Low Power Mode | Shortcut or menu item (showing state) toggles low power for battery and adapter after an admin prompt. Only on Macs with a battery. | toggles | action | [Verified](../verification/evidence/low-power-toggle.json) |
| Toggle grayscale | Turns the grayscale color filter on or off from a shortcut or menu. | toggles | action | [Verified](../verification/evidence/grayscale-toggle.json) |
| Toggle desktop icons | Hides or shows desktop files; checkmark when visible. They reappear in Mission Control and wallpaper reveal unless Hide permanently is on, which restarts Finder. | toggles | action | [Verified](../verification/evidence/desktop-icons-toggle.json) |
| Toggle desktop widgets | Hides or shows desktop widgets from a shortcut or menu; they still appear in Mission Control and wallpaper reveal. | toggles | action | [Verified](../verification/evidence/desktop-widgets-toggle.json) |
| Toggle icons and widgets | Hides or shows desktop icons and widgets together from a shortcut or menu. | toggles | action | [Verified](../verification/evidence/desktop-icons-widgets-toggle.json) |
| Toggle hot corners | Disables all hot corners and later restores each corner's action. Option in the menu opens the system configuration. | toggles | action | [Verified](../verification/evidence/hot-corners-toggle.json) |
| Toggle menu bar auto-hide | Turns desktop menu bar auto-hide on or off, keeping the fullscreen choice. | toggles | action | [Verified](../verification/evidence/menu-bar-autohide-toggle.json) |
| Toggle function key behavior | Switches F keys between standard and media functions on the built-in MacBook keyboard and Magic Keyboard. | toggles | action | Not verified |
| Toggle iPhone notifications | Menu item with checkmark turns mirrored iPhone notifications off or on; needs a Mac that supports them. | toggles | action | Not verified |
| Copy a link to a Mail message | With Mail frontmost, a shortcut or menu item copies message:// links, titled by subject, for the selected messages. Messages without a message ID cannot be linked. | apple apps | action | [Verified](../verification/evidence/mail-copy-link.json) |
| Copy a link to a note | With Notes frontmost, a shortcut or menu item copies applenotes:note links, titled by note name, for the selected notes. | apple apps | action | [Verified](../verification/evidence/notes-copy-link.json) |
| Navigate Safari with Delete | Delete goes back and Shift+Delete goes forward in Safari via its hidden setting; offers to restart Safari. | apple apps | behavior | [Verified](../verification/evidence/safari-delete-navigation.json) |
| TextEdit opens a blank document | TextEdit launches to a new document instead of the file picker; offers to restart it. | apple apps | behavior | Not verified |
| Override the Maps language | Sets the Maps app language separately from the system, or System Default; offers to restart Maps. | apple apps | behavior | [Verified](../verification/evidence/maps-language.json) |
| Sleep the displays | Menu action and shortcut that turns off all displays. | system | action | [Verified](../verification/evidence/sleep-displays.json) |
| Start the screen saver | Shortcut or optional menu item that starts the configured screen saver. | system | action | [Verified](../verification/evidence/start-screen-saver.json) |
| Open Hide My Email settings | Jumps straight to the Hide My Email pane in System Settings. | system | action | Not verified |
| Open Private Relay settings | Jumps straight to the iCloud Private Relay pane in System Settings. | system | action | Not verified |
| Open VPN and Filters settings | Jumps straight to the VPN & Filters pane in System Settings. | system | action | [Verified](../verification/evidence/open-vpn-filters.json) |
| Use hidden accent colors | Choose an iMac or MacBook Neo accent on any Mac, with preview and reset; apps must reopen. Cannot change an iMac's or Neo's built-in color. | system | action | [Verified](../verification/evidence/hidden-accent-colors.json) |
| Flush the DNS cache | Clears the macOS DNS cache after an admin password prompt. | system | action | [Verified](../verification/evidence/flush-dns.json) |
| Clear recent items | Clears the macOS recent items lists. | system | action | [Verified](../verification/evidence/clear-recent-items.json) |
| Stop text clipping files | Disables dragging of selected text everywhere, so no .textClipping files get created; apps must reopen. | system | behavior | [Verified](../verification/evidence/block-text-drag.json) |
| New Text File | Creates a text file from an empty-area click only, using the default extension, and starts renaming it. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.new-text-file.json) |
| New From Template | Empty-area submenu of files in Documents/Nitfix/Templates; subfolders nest and can be copied whole. Names support date placeholders like {datetime-fixed}; optionally opens the file after naming. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.new-from-template.json) |
| Open in New Window | Opens selected folders, including sidebar items, each in a new window even when Finder prefers tabs. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.open-in-new-window.json) |
| Image and video dimensions | For one selected image or video, shows width by height; clicking copies it. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.dimensions.json) |
| File size | Shows the selection's size in the menu. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.file-size.json) |
| Date Created | Shows the file's creation date; clicking copies it. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.date-created.json) |
| Date Modified | Shows when the file last changed; clicking copies it. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.date-modified.json) |
| Date Added | Shows when the file was added to its folder; clicking copies it. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.date-added.json) |
| Copy Path | Copies the full path of each selected item, one per line; on empty area, the open folder's path. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.copy-path.json) |
| Copy Filename | Copies selected names with extensions, one per line; label is plural for several items. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.copy-filename.json) |
| Copy File URL | Copies file URLs, one per line; opening such a link reveals the item in Finder. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.copy-file-url.json) |
| Copy Markdown Link | Copies [name](file URL) links, one per line. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.copy-markdown-link.json) |
| Copy Contents | Copies the text of a text file; shown only for text files, not PDFs or Pages documents. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.copy-contents.json) |
| Open Folder With | Submenu of apps that declare they can open folders, to open the selected folder. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.open-folder-with.json) |
| Make Symlink | Creates and selects Symlink - name beside each item, pointing at the absolute original; falls back to Downloads when the folder is not writable. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.make-symlink.json) |
| Cut | Marks selected files to be moved by the next Paste or Paste Here. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.cut.json) |
| Paste | On a destination folder, moves the files previously cut from this menu. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.paste.json) |
| Paste Here | On a file, pastes clipboard items into its folder, moving them if they were cut from this menu. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.paste-here.json) |
| Move To… | Asks for a destination each time and moves the selection there. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.move-to-chosen.json) |
| Move To | Submenu of saved folders and their direct subfolders; optional recent folders; Shift shows the files afterwards. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.move-to.json) |
| Move To inline | Puts saved destinations directly in the menu as Move to Name, with per-destination source folder limits and optional folder icons. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.move-to-inline.json) |
| Copy To… | Asks for a destination each time and copies the selection there. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.copy-to-chosen.json) |
| Copy To | Submenu of saved folders and their direct subfolders that receive copies. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.copy-to.json) |
| Copy To inline | Puts saved destinations directly in the menu as Copy to Name, with per-destination source folder limits and optional folder icons. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.copy-to-inline.json) |
| Copy Here… | On a folder or empty area, pick files or folders anywhere and copy them into it. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.copy-here.json) |
| Move Here… | On a folder or empty area, pick files or folders anywhere and move them into it. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.move-here.json) |
| Share submenu | A classic submenu of share services, able to omit AirDrop, Messages, and Mail. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.share.json) |
| Inline share services | Selected share extensions appear directly in the menu; chosen in settings. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.inline-share.json) |
| Open in App | An Open in Name item per configured app, shown only for types it opens; code editors also appear for folders, text files, and empty areas. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.open-in-app.json) |
| Open in Terminal | On folders or empty area only; opens a running or installed Terminal, iTerm, Ghostty, kitty, WezTerm, Alacritty, Warp, Prompt, Kaku, Rex, or cmux there, named in the label. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.open-in-terminal.json) |
| AirDrop | Shares the selection via AirDrop; says so if AirDrop is excluded from the Share menu. | finder menu | finder item | Not verified |
| Email | New message in the default mail app with the selection attached; Mail, Outlook, Spark, Mimestream, Airmail, Canary, eM Client, not Thunderbird. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.email.json) |
| Run Shortcut | Submenu that passes the selected files to a chosen shortcut. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.run-shortcut.json) |
| Update Modified Date | Sets the modification date of selected items to now. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.update-modified-date.json) |
| Folder Color | Color submenu, including None, shown when all selected items are folders. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.folder-color.json) |
| Toggle Hidden Files | Shows or hides hidden files until Finder restarts. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.toggle-hidden-files.json) |
| New Folder Inside | For a single selected folder, creates a folder inside and starts renaming it. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.new-folder-inside.json) |
| Flatten Folder | Confirms, then moves all nested files (hidden too, packages whole) to the folder root, numbering name clashes and deleting empty subfolders. For one folder with nested files or its empty area. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.flatten-folder.json) |
| Make Executable | Adds execute permission; shown only for non-executable files, not images, video, PDF, HTML, or JSON. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.make-executable.json) |
| Invert Selection | Selects exactly the unselected items in the current Finder window. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.invert-selection.json) |
| Delete Immediately… | Confirms, then permanently deletes the selection, bypassing the Trash. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.delete-immediately.json) |
| Copy Checksum | Files only: submenu copying SHA-1, SHA-256, SHA-384, SHA-512, MD5, or CRC32. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.copy-checksum.json) |
| Unquarantine | Removes the quarantine attribute from selected items; shown only when present. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.unquarantine.json) |
| Scan QR Code | For image files only; copies the decoded contents. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.scan-qr-code.json) |
| Rename with AI | For images and PDFs; renames with an on-device AI description, using the screenshot naming style and date options. | finder menu | finder item | Not verified |
| Restore Original Name | Gives an AI-renamed file its earlier name; shown only for such files. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.restore-original-name.json) |
| Print | Prints on the default printer with no dialog; hidden for folders, ZIPs, audio, and video. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.print.json) |
| Remove Location Metadata | Strips GPS data from JPEG, JPEG XL, HEIC, PNG, and TIFF images that have it, trashing a copy of the original. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.remove-location.json) |
| Remove All Metadata | Strips all metadata except orientation from supported images, trashing a copy of the original. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.remove-metadata.json) |
| Lock | Sets the Finder Locked flag on selected items. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.lock.json) |
| Unlock | Clears the Finder Locked flag on selected items. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.unlock.json) |
| Git: Go to Root | Inside a repository only; navigates the current window to the repository root. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.git-root.json) |
| Git: Show on GitHub | Opens the item on GitHub at the current commit; needs an origin or upstream GitHub remote. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.git-github.json) |
| App: Bundle Identifier | For one selected app, shows its bundle id; clicking copies it. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.app-bundle-id.json) |
| App: Version | For one selected app, shows its version; clicking copies it. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.app-version.json) |
| App: Show on App Store | For one selected app, opens its page in the App Store app. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.app-store-show.json) |
| App: Copy App Store URL | Copies shareable App Store links for the selected apps. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.app-store-url.json) |
| Is Identical? | Compares contents of two or more files, ignoring names and dates; shows Not Identical at once when sizes differ, else an alert. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.is-identical.json) |
| Is Identical… | Opens a window that groups identical files, lists unique ones, and accepts more via drag and drop. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.is-identical-interactive.json) |
| Copy Folder Tree | Copies a box-drawing tree, folders first, no hidden files, packages as one line, truncated past 1000 items. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.copy-folder-tree.json) |
| Combine Contents of Folders | For two or more folders: after confirmation, moves direct contents into the alphabetically first, renaming clashes and deleting emptied folders. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.combine-folders.json) |
| Show Original | Shown only for symlinks; reveals the target. | finder menu | finder item | [Verified](../verification/evidence/finder-menu.show-symlink-original.json) |
| Copy Path | Copies the paths of the selected items; works in synced folders. | services | service | [Verified](../verification/evidence/service.copy-path.json) |
| Copy Filename | Copies the selected filenames. | services | service | [Verified](../verification/evidence/service.copy-filename.json) |
| Copy File URL | Copies file URLs that reveal the items in Finder when opened. | services | service | [Verified](../verification/evidence/service.copy-file-url.json) |
| Copy Markdown Link | Copies Markdown links to the selected items. | services | service | [Verified](../verification/evidence/service.copy-markdown-link.json) |
| Copy File Contents | Copies the contents of selected text files. | services | service | [Verified](../verification/evidence/service.copy-file-contents.json) |
| Copy Checksum | Copies a file's SHA-1, SHA-256, SHA-384, SHA-512, MD5, or CRC32. | services | service | [Verified](../verification/evidence/service.copy-checksum.json) |
| AirDrop | Shares the selected files via AirDrop. | services | service | Not verified |
| Run Shortcut | Passes the selected files to a chosen shortcut. | services | service | [Verified](../verification/evidence/service.run-shortcut.json) |
| Scan QR Code | Decodes QR codes in selected images and copies the contents. | services | service | [Verified](../verification/evidence/service.scan-qr-code.json) |
| Rename with AI | Renames images and PDFs from an on-device AI description; works in iCloud folders. | services | service | Not verified |
| Restore Original Name | Restores the earlier name of AI-renamed files. | services | service | [Verified](../verification/evidence/service.restore-original-name.json) |
| Email | Attaches the selected files to a new message in the default mail app; not Thunderbird. | services | service | [Verified](../verification/evidence/service.email.json) |
| Open URLs | Opens the URLs given or detected in the selected text. | services | service | [Verified](../verification/evidence/service.open-urls.json) |
| Copy URLs | Copies the URLs given or detected in the selected text. | services | service | [Verified](../verification/evidence/service.copy-urls.json) |
| Move To… | Finder only; asks for a destination and moves the selection. | services | service | [Verified](../verification/evidence/service.move-to.json) |
| Copy To… | Finder only; asks for a destination and copies the selection. | services | service | [Verified](../verification/evidence/service.copy-to.json) |
| Open in Terminal | Finder folders only; opens them in a supported terminal app. | services | service | [Verified](../verification/evidence/service.open-in-terminal.json) |
| Update Modified Date | Finder only; sets the modification date of the selection to now. | services | service | [Verified](../verification/evidence/service.update-modified-date.json) |
| Make Symlink | Finder only; creates a symlink beside each selected item. | services | service | [Verified](../verification/evidence/service.make-symlink.json) |
| Unquarantine | Finder only; removes the quarantine attribute. | services | service | [Verified](../verification/evidence/service.unquarantine.json) |
| New Folder Inside | Finder only; creates a folder inside the selected one and starts renaming it. | services | service | [Verified](../verification/evidence/service.new-folder-inside.json) |
| Flatten Folder | Finder only; moves nested files up to the folder root. | services | service | [Verified](../verification/evidence/service.flatten-folder.json) |
| Make File Executable | Finder only; adds execute permission. | services | service | [Verified](../verification/evidence/service.make-executable.json) |
| New Text File in Finder | Creates a text file in the current folder; reached by right-clicking any item in it. | services | service | [Verified](../verification/evidence/service.new-text-file.json) |
| Invert Selection in Finder | Selects the unselected items instead of the selected ones. | services | service | [Verified](../verification/evidence/service.invert-selection.json) |
| Toggle Hidden Files in Finder | Shows or hides hidden files. | services | service | [Verified](../verification/evidence/service.toggle-hidden-files.json) |
| Lock | Finder only; locks items against change, rename, and deletion. | services | service | [Verified](../verification/evidence/service.lock.json) |
| Unlock | Finder only; unlocks locked items. | services | service | [Verified](../verification/evidence/service.unlock.json) |
| Are Files Identical? | Finder only; reports whether two or more selected files match. | services | service | [Verified](../verification/evidence/service.are-identical.json) |
| Are Files Identical? (Interactive) | Finder only; opens the comparison window with drag and drop and grouped results. | services | service | [Verified](../verification/evidence/service.are-identical-interactive.json) |
| Copy Folder Tree | Finder only; copies the folder structure as a visual tree. | services | service | [Verified](../verification/evidence/service.copy-folder-tree.json) |
| Combine Contents of Folders | Finder only; moves folder contents into the alphabetically first folder and deletes emptied ones. | services | service | [Verified](../verification/evidence/service.combine-folders.json) |
| Show Symlink Original | Finder only; reveals the target of a symlink. | services | service | [Verified](../verification/evidence/service.show-symlink-original.json) |
| Pick Color | Lets the user sample a screen color and returns it. | shortcuts | intent | [Verified](../verification/evidence/intent.pick-color.json) |
| Rename Files with AI | Renames input images and PDFs with on-device AI descriptions. | shortcuts | intent | Not verified |
| Scan QR Code (Interactive) | User selects a screen region; returns the decoded codes. | shortcuts | intent | [Verified](../verification/evidence/intent.scan-code-interactive.json) |
| Capture Text (Interactive) | User selects a screen region; returns the recognized text. | shortcuts | intent | [Verified](../verification/evidence/intent.capture-text.json) |
| Capture and Translate Text (Interactive) | User selects a screen region and its text is translated. | shortcuts | intent | [Verified](../verification/evidence/intent.capture-translate-text.json) |
| Get Links to Selected Mail Messages | Returns links for the messages selected in Mail. | shortcuts | intent | [Verified](../verification/evidence/intent.get-mail-links.json) |
| Copy Links to Selected Mail Messages | Copies links for the messages selected in Mail. | shortcuts | intent | [Verified](../verification/evidence/intent.copy-mail-links.json) |
| Get Links to Selected Notes | Returns links for the notes selected in Notes. | shortcuts | intent | [Verified](../verification/evidence/intent.get-note-links.json) |
| Copy Links to Selected Notes | Copies links for the notes selected in Notes. | shortcuts | intent | [Verified](../verification/evidence/intent.copy-note-links.json) |
| Start Cleaning Mode | Starts cleaning mode, blacking the screen and blocking input. | shortcuts | intent | [Verified](../verification/evidence/intent.start-cleaning-mode.json) |
| Start Cat Mode | Starts cat mode, blocking keyboard and mouse. | shortcuts | intent | [Verified](../verification/evidence/intent.start-cat-mode.json) |
| Export App Settings | Exports chosen apps' settings as .app-settings files. | shortcuts | intent | [Verified](../verification/evidence/intent.export-app-settings.json) |
| Get Auto-Quit State | Returns whether automatic quit and hide is enabled. | shortcuts | intent | [Verified](../verification/evidence/intent.get-auto-quit.json) |
| Set Auto-Quit State | Turns automatic quit and hide on or off. | shortcuts | intent | [Verified](../verification/evidence/intent.set-auto-quit.json) |
| Get Dock Edge Activation | Returns whether the Dock may appear from the screen edge. | shortcuts | intent | [Verified](../verification/evidence/intent.get-dock-edge-activation.json) |
| Set Dock Edge Activation | Allows or blocks the Dock appearing from the screen edge. | shortcuts | intent | [Verified](../verification/evidence/intent.set-dock-edge-activation.json) |
| Get Keep Awake State | Returns whether keep awake is active. | shortcuts | intent | [Verified](../verification/evidence/intent.get-keep-awake.json) |
| Set Keep Awake State | Starts or stops keeping the Mac awake. | shortcuts | intent | [Verified](../verification/evidence/intent.set-keep-awake.json) |
| Get Sound Mute State | Returns whether sound output is muted. | shortcuts | intent | [Verified](../verification/evidence/intent.get-sound-mute.json) |
| Set Sound Mute State | Mutes, unmutes, or toggles sound output. | shortcuts | intent | [Verified](../verification/evidence/intent.set-sound-mute.json) |
| Get Microphone Mute State | Returns whether the microphone is muted. | shortcuts | intent | [Verified](../verification/evidence/intent.get-mic-mute.json) |
| Set Microphone Mute State | Mutes, unmutes, or toggles the microphone. | shortcuts | intent | [Verified](../verification/evidence/intent.set-mic-mute.json) |
| Toggle Finder | Shows Finder, or hides it if frontmost. | shortcuts | intent | [Verified](../verification/evidence/intent.toggle-finder.json) |
| Toggle Terminal | Shows Terminal, or hides it if frontmost. | shortcuts | intent | [Verified](../verification/evidence/intent.toggle-terminal.json) |
| Toggle Passwords Menu Bar Window | Opens or closes the Passwords menu bar window. | shortcuts | intent | [Verified](../verification/evidence/intent.toggle-passwords-window.json) |
| Toggle Weather Menu Bar Window | Opens or closes the Weather menu bar window. | shortcuts | intent | [Verified](../verification/evidence/intent.toggle-weather-window.json) |
| Toggle Now Playing Window | Opens or closes the Now Playing window. | shortcuts | intent | [Verified](../verification/evidence/intent.toggle-now-playing-window.json) |
| Toggle Hot Corners | Disables hot corners or restores them. | shortcuts | intent | [Verified](../verification/evidence/intent.toggle-hot-corners.json) |
| Show Poof Animation | Plays the poof cloud animation on screen. | shortcuts | intent | [Verified](../verification/evidence/intent.show-poof-animation.json) |
| Get Media Keys App Control Target | Returns which app media keys are sent to. | shortcuts | intent | [Verified](../verification/evidence/intent.get-media-keys-target.json) |
| Set Media Keys App Control Target | Sets media keys to Music, Podcasts, Spotify, or system default. | shortcuts | intent | Not verified |
| Get Latest Screenshots | Returns the most recent screenshot files. | shortcuts | intent | [Verified](../verification/evidence/intent.get-latest-screenshots.json) |
| Cycle Audio Output | Switches to the next output device. | shortcuts | intent | [Verified](../verification/evidence/intent.cycle-audio-output.json) |
| Cycle Audio Input | Switches to the next input device. | shortcuts | intent | [Verified](../verification/evidence/intent.cycle-audio-input.json) |
| Isolate Window | Hides other apps and minimizes the app's other windows. | shortcuts | intent | [Verified](../verification/evidence/intent.isolate-window.json) |
| Set Default Browser | Changes the default browser without a prompt. | shortcuts | intent | [Verified](../verification/evidence/intent.set-default-browser.json) |
| Set Folder Color | Applies a hex color to input folders, including iCloud folders. | shortcuts | intent | Not verified |
| Set Function Keys Enabled | Sets whether F keys act as standard function keys. | shortcuts | intent | Not verified |
| Set iOS Notifications Enabled | Turns mirrored iPhone notifications on or off. | shortcuts | intent | Not verified |
| Set Grayscale Mode | Turns grayscale on, off, or toggles it. | shortcuts | intent | [Verified](../verification/evidence/intent.set-grayscale.json) |
| Switch Space | Jumps to the next or previous Space without animation. | shortcuts | intent | [Verified](../verification/evidence/intent.switch-space.json) |
| Toggle Hidden Files in Finder | Shows or hides hidden files. | shortcuts | intent | [Verified](../verification/evidence/intent.toggle-hidden-files.json) |
