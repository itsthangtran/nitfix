# Hardware session

Some features cannot be tried in the test Mac we use every day, because it has no trackpad, no battery, no iPhone and no Apple Account. This list is for one person at a real Mac. It is planned for one sitting of about 49 minutes.

## Before you start

- A MacBook with macOS 27, Apple Intelligence turned on, True Tone and a keyboard with a light. Know the admin password.
- An Apple Account with iCloud+ signed in on the Mac and on an iPhone. The iPhone is unlocked and next to the Mac. AirDrop is set to receive from everyone on both.
- At least one song in Music, one note in Notes, one photo and one PDF on the desktop. Podcasts has one episode ready.
- A fresh copy of Nitfix that has no permission yet.

macOS has a new name for the Accessibility permission. Nitfix shows it on its Permissions page.

How to use Nitfix here: open its window from the menu bar icon and pick a group on the left. A feature that works by itself starts when you turn it on. An action shows up in the menu of the Nitfix icon once it is turned on. Under Options you can also record a shortcut for it.

Tick a line only when you saw the result yourself. When something else happens, write down what you saw. Turn each feature off again before the next one.

## 1. Permissions (12 minutes)

Do this part first, while Nitfix has no permission. Do not allow Full Disk Access until the last two lines.

- [ ] **Accessibility prompt**
  - Set up: Nitfix has no permission yet.
  - Do: Turn on "Dock > Swipe down on a Dock icon". Click "Open System Settings" next to the warning and allow Nitfix.
  - Must happen: The warning says that Accessibility is needed. It goes away after you allow Nitfix.
- [ ] **Navigate Safari with Delete, without Full Disk Access** ("Apple apps" group)
  - Set up: Open two pages after each other in one Safari tab.
  - Do: Turn the feature on, open Safari again and press Delete.
  - Must happen: Nitfix says it needs Full Disk Access. Safari stays on the same page.
- [ ] **TextEdit opens a blank document, without Full Disk Access**
  - Set up: Quit TextEdit.
  - Do: Turn the feature on and open TextEdit.
  - Must happen: Nitfix says it needs Full Disk Access. TextEdit still opens with its file window.
- [ ] **Override the Maps language, without Full Disk Access**
  - Set up: Quit Maps.
  - Do: Turn the feature on, choose another language and open Maps.
  - Must happen: Nitfix says it needs Full Disk Access. Maps keeps its language.
- [ ] **Move received AirDrop files, without Full Disk Access**
  - Set up: Choose a folder in the options.
  - Do: Turn the feature on.
  - Must happen: Nitfix says it needs Full Disk Access.
- [ ] **Copy a link to a note, without Full Disk Access**
  - Set up: Turn the action on. Copy the word "before". Select a note in Notes.
  - Do: Pick the action from the Nitfix menu, then paste somewhere.
  - Must happen: A message says that it needs Full Disk Access. The pasted text is still "before".
- [ ] **Export app settings, without Full Disk Access**
  - Set up: Turn the action on.
  - Do: Pick it from the Nitfix menu.
  - Must happen: A message says that it needs Full Disk Access. No new file is in Downloads.
- [ ] **Import app settings, without Full Disk Access**
  - Set up: Turn the action on.
  - Do: Pick it from the Nitfix menu.
  - Must happen: A message says that it needs Full Disk Access. No app loses its settings.
- [ ] **Shortcuts actions, without Full Disk Access**
  - Set up: In Shortcuts, make three shortcuts with one Nitfix action each: "Get Links to Selected Notes", "Copy Links to Selected Notes" and "Export App Settings".
  - Do: Run each one while a note is selected.
  - Must happen: Each one stops with a message about Full Disk Access.
- [ ] **Permission question of Shortcuts**
  - Set up: In Shortcuts, make a shortcut by hand with the Nitfix action "Get Keep Awake State". Do not import one.
  - Do: Run it three times. If a question appears, click the button that allows it.
  - Must happen: Every run finishes. Write down whether macOS asked once or each time.
- [ ] **Clear recent items, without Full Disk Access**
  - Set up: This line needs a special test copy of Nitfix in which this action does not ask for the permission. Skip it with the normal copy. Open a text file, so that Apple menu > Recent Items lists it.
  - Do: Pick "Clear recent items" from the Nitfix menu and open Apple menu > Recent Items.
  - Must happen: The list is empty and no message appears.
- [ ] **Full Disk Access prompt**
  - Set up: "Navigate Safari with Delete" is on and shows its warning.
  - Do: Click "Open System Settings" next to the warning, allow Nitfix and let macOS open it again.
  - Must happen: The warning is gone.
- [ ] **The same features with Full Disk Access**
  - Set up: Nitfix now has Full Disk Access.
  - Do: Try the Safari, Maps, note link, export, import and recent items lines once more.
  - Must happen: Each one now does its job, and no message about the permission appears.

## 2. Trackpad (4 minutes)

- [ ] **Swipe down on a Dock icon**
  - Set up: Turn on App Exposé in the trackpad settings of macOS. Open two TextEdit windows and make Finder the active app.
  - Do: Put the pointer on TextEdit in the Dock and swipe down with the App Exposé fingers.
  - Must happen: You see the windows of TextEdit, not those of Finder.
- [ ] **Trackpad gesture for middle click**
  - Set up: Keep the options at "Tap" and 3 fingers. Turn off the three-finger tap for Look Up in macOS. Open a web page.
  - Do: Tap a link with three fingers. Repeat with "Click" chosen in the options.
  - Must happen: Each time, the link opens in one new tab.
- [ ] **Change volume with trackpad gestures**
  - Set up: Choose "Slide on the left side". Play a song.
  - Do: Slide one finger up and down along the left edge. Then turn on "Side slides need Shift" and slide with and without Shift.
  - Must happen: The volume follows the finger. With the Shift option on, it changes only while Shift is held.
- [ ] **Change brightness with trackpad gestures**
  - Set up: Choose "Slide on the right side".
  - Do: Slide one finger up and down along the right edge.
  - Must happen: The screen gets brighter and darker with the finger.

## 3. Keys (6 minutes)

- [ ] **Caps Lock as Hyper key**
  - Set up: Turn it on. Click into the shortcut field of any Nitfix action.
  - Do: Hold Caps Lock and press K. Then tap Caps Lock alone and type a letter.
  - Must happen: The field shows Control, Option, Shift, Command and K. The tap does nothing, and the letter is small.
- [ ] **Remove the Caps Lock delay**
  - Set up: Turn off the Hyper key first, then turn this on.
  - Do: Tap Caps Lock very briefly several times. Let the Mac sleep, wake it and try again.
  - Must happen: The light reacts to every tap, also after sleep.
- [ ] **Finer volume key steps**
  - Set up: Choose "Quarter" as the step size.
  - Do: Press the volume up key four times. Then press it once with Option held.
  - Must happen: Four presses move the volume as far as the one press with Option.
- [ ] **Finer brightness key steps**
  - Set up: Choose "Quarter" as the step size.
  - Do: Press the brightness up key four times. Then press it once with Option held.
  - Must happen: Four presses change the screen as much as the one press with Option.
- [ ] **Raise keyboard brightness**
  - Set up: Record a shortcut. Sit in a dark place or cover the light sensor.
  - Do: Press the shortcut three times. Repeat with "Show the on-screen indicator" on.
  - Must happen: The keys get brighter each time. With the option on, macOS also shows its indicator.
- [ ] **Lower keyboard brightness**
  - Set up: Record a shortcut.
  - Do: Press the shortcut three times.
  - Must happen: The keys get darker each time.
- [ ] **Toggle function key behavior**
  - Set up: Turn the action on.
  - Do: Pick it from the Nitfix menu and press F1. Pick it again and press F1.
  - Must happen: F1 changes the screen brightness in one state and not in the other. The check mark in the menu follows.
- [ ] **Set Function Keys Enabled** (Shortcuts action)
  - Set up: Make a shortcut with this action.
  - Do: Run it once with on and once with off, and press F1 after each.
  - Must happen: With on, F1 leaves the brightness alone. With off, F1 changes it.

## 4. Display (2 minutes)

- [ ] **Toggle Night Shift**
  - Set up: Turn the action on.
  - Do: Pick it from the Nitfix menu twice.
  - Must happen: The screen turns warmer, then goes back. The check mark follows.
- [ ] **Toggle True Tone**
  - Set up: Turn the action on and open Displays in System Settings.
  - Do: Pick it from the Nitfix menu twice.
  - Must happen: The True Tone switch in System Settings changes and changes back.

## 5. Audio (7 minutes)

- [ ] **Stop Music from opening**
  - Set up: Quit Music and every other player. Turn the feature on.
  - Do: Press the play key. Then open Music from the Dock.
  - Must happen: After the play key, Music does not stay open. From the Dock, it opens as usual.
- [ ] **Send media keys to one app**
  - Set up: Turn off "Stop Music from opening". Choose Music as the player and play a video in Safari.
  - Do: Press the play key, then the next track key. Repeat with Podcasts as the player.
  - Must happen: The chosen app plays and changes the track. The video does not react.
- [ ] **Set Media Keys App Control Target** (Shortcuts action)
  - Set up: Make a shortcut that sets the target to Podcasts.
  - Do: Run it and press the play key. Then set the target to the system default and run it again.
  - Must happen: Podcasts plays. After the second run, the play key works as macOS does it.
- [ ] **Toggle microphone mute**
  - Set up: Start a recording in Voice Memos. Set "Show in the menu bar" to "Always" and turn on "Play a sound".
  - Do: Pick the action from the Nitfix menu, speak, pick it again and speak.
  - Must happen: The recording is flat while muted and moves again after. The icon, the sound and the message on the screen match.
- [ ] **Mute the mic while typing**
  - Set up: Keep Voice Memos recording and open a text window.
  - Do: Speak while you type for five seconds, then stop typing and keep speaking.
  - Must happen: The recording is flat while you type and moves again shortly after.

## 6. AirDrop (5 minutes)

- [ ] **Pick the AirDrop target automatically**
  - Set up: Enter the exact name of the iPhone as "Device name".
  - Do: Share a photo from Finder with Share > AirDrop and do not touch anything else.
  - Must happen: Nitfix picks the iPhone by itself and the photo arrives once.
- [ ] **AirDrop** in the Finder menu
  - Set up: Turn it on in the "Finder menu" group.
  - Do: Right-click a photo, pick AirDrop from Nitfix and send it to the iPhone.
  - Must happen: The AirDrop window opens with that photo and the photo arrives.
- [ ] **AirDrop** in the Services menu
  - Set up: Turn it on in the "Services" group and select two files in Finder.
  - Do: Pick Finder > Services > AirDrop and send them to the iPhone.
  - Must happen: Both files arrive.
- [ ] **Move received AirDrop files**
  - Set up: Choose a folder as "Move received files to".
  - Do: Send a file from the iPhone to the Mac.
  - Must happen: The file is in the chosen folder and not in Downloads. No Finder window opens.
- [ ] **Stop AirDrop opening Finder**
  - Set up: Turn off "Move received AirDrop files". Turn this on and keep typing in a text window.
  - Do: Send a file from the iPhone to the Mac.
  - Must happen: The file is in Downloads, no Finder window opens and you can keep typing.

## 7. Apple Account and iPhone (5 minutes)

- [ ] **Open Hide My Email settings**
  - Set up: Allow Accessibility for Nitfix. Quit System Settings.
  - Do: Pick the action from the Nitfix menu.
  - Must happen: System Settings opens at Hide My Email.
- [ ] **Open Private Relay settings**
  - Set up: Quit System Settings.
  - Do: Pick the action from the Nitfix menu.
  - Must happen: System Settings opens at Private Relay.
- [ ] **TextEdit opens a blank document**
  - Set up: Quit TextEdit. With the feature off, check that TextEdit opens with its file window, then quit it again.
  - Do: Turn the feature on and open TextEdit. Then turn it off and open TextEdit again.
  - Must happen: With the feature on, an empty document appears. With it off, the file window is back.
- [ ] **Toggle iPhone notifications**
  - Set up: Notifications from the iPhone already show on the Mac.
  - Do: Pick the action from the Nitfix menu. Look at System Settings > Notifications > "Allow notifications from iPhone". Pick it again and look again.
  - Must happen: The switch changes, and changes back. The check mark in the menu matches it both times.
- [ ] **Set iOS Notifications Enabled** (Shortcuts action)
  - Set up: Make a shortcut with this action.
  - Do: Run it with off and then with on, and look at the same switch after each.
  - Must happen: The switch matches each time.
- [ ] **Set Folder Color** (Shortcuts action)
  - Set up: Make a folder in iCloud Drive and wait until it is uploaded. Make a shortcut that passes this folder to the action, with the color #FF8800.
  - Do: Run it and look at the folder in Finder. Wait a minute and look again.
  - Must happen: The folder is orange both times, and iCloud Drive shows no error for it.
- [ ] **Turn off Universal Clipboard**
  - Set up: Check that text copied on the Mac can be pasted on the iPhone.
  - Do: Turn the feature on, copy new text on the Mac and paste on the iPhone. Then turn it off and try once more.
  - Must happen: The new text does not reach the iPhone while the feature is on. It does again after.

## 8. Apple Intelligence (2 minutes)

- [ ] **Name screenshots with AI**
  - Set up: Turn it on and set "Add the date" to "At the start".
  - Do: Take a screenshot of a web page and wait a few seconds.
  - Must happen: The file name starts with the date and says what the picture shows.
- [ ] **Rename with AI** in the Finder menu
  - Set up: Turn it on in the "Finder menu" group.
  - Do: Right-click the photo and pick "Rename with AI".
  - Must happen: The photo gets a name that fits it and still opens.
- [ ] **Rename with AI** in the Services menu
  - Set up: Turn it on in the "Services" group. Put the PDF in iCloud Drive and select it.
  - Do: Pick Finder > Services > Rename with AI.
  - Must happen: The PDF gets a name that fits it and still opens.
- [ ] **Rename Files with AI** (Shortcuts action)
  - Set up: Make a shortcut that takes files and passes them to this action.
  - Do: Run it with a photo and a PDF.
  - Must happen: Both files get names that fit them.
- [ ] **Paste clipboard content as a file, named by Apple Intelligence**
  - Set up: Turn it on in the "Finder" group with its Apple Intelligence option. Copy a paragraph of text.
  - Do: Press Command+V in a Finder window.
  - Must happen: A new file with that text appears, and its name fits the text.

## 9. Power (1 minute)

- [ ] **Toggle Low Power Mode**
  - Set up: Turn the action on and open Battery in System Settings.
  - Do: Pick the action from the Nitfix menu and enter the admin password. Pick it again.
  - Must happen: Low Power Mode turns on for battery and power adapter, then off. The check mark follows.

## 10. Camera and microphone (5 minutes)

- [ ] **Quit or hide inactive apps, while the camera is on**
  - Set up: Add a rule that quits Calculator after 1 minute. Open Calculator and turn on the camera in Photo Booth.
  - Do: Keep Photo Booth in front for 90 seconds. Then quit Photo Booth and wait another 90 seconds.
  - Must happen: Calculator stays open while the camera is on. It quits after the camera is off.
- [ ] **Quit or hide inactive apps, while an app uses the microphone**
  - Set up: Change the rule to Voice Memos and add a second rule that quits Calculator after 1 minute. Start a recording in Voice Memos and open Calculator.
  - Do: Go to Finder for 90 seconds. Then stop the recording, go back to Finder and wait another 90 seconds.
  - Must happen: Calculator quits after about a minute, but Voice Memos stays open while it records. It quits after the recording has ended.

## After the session

Turn off everything you turned on, delete the test files and shortcuts, and check that the microphone is on.
