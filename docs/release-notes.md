This version fixes problems with cut and paste, keyboard layouts and shortcuts. There are no new features.

## Fixed

- **Cut and paste files in Finder:** Command+X with nothing selected no longer turns your next copy into a move. Before, if you then copied files within three seconds and pasted them, they left their old place.
- **Quit apps with their last window:** Command+W is recognized after you change the keyboard layout. Before, Nitfix kept the layout from when you turned the feature on.
- **Shortcuts:** a shortcut that macOS accepts too late is given back. Before, its keys could do nothing at all until you quit Nitfix.
- **Password fields:** Nitfix is more careful when it checks whether an app reads a password. No failure was seen.

## Update

Quit Nitfix, then replace it with this version. Your choices, shortcuts and permissions stay.

## What is in it

- **Fixes:** cut and paste files in Finder, Option+N for a new text file, no accidental Command+Q, hide an app from the Dock, bring back minimized windows, stop Music from opening, quit apps with their last window, green button fills the screen.
- **Menu bar:** keep the Mac awake, mute the microphone, next sound output, clear all notifications, eject all disks, show desktop icons, Cleaning mode, Cat mode.
- **Screen capture:** copy text, scan a code, pick a color, copy new screenshots, open new screenshots for markup.

## Install

You need macOS 27 on a Mac with Apple silicon.

1. Quit Nitfix if it is running.
2. Download `Nitfix-0.5.2.zip` below, open it, and move Nitfix to the Applications folder.
3. Open Nitfix. macOS blocks it, because this release is not notarized by Apple. Click **Done**.
4. Open System Settings > Privacy & Security, scroll down to Security and click **Open Anyway**, then **Open Anyway** again, and enter your password.

To check the download, run `shasum -a 256 Nitfix-0.5.2.zip` and compare the result with the `.sha256` file.

## Known limits

- **Cleaning mode** and **Cat mode** cannot block the power button or Touch ID, which can lock the screen and so end the mode. Caps Lock may turn on while you wipe. Neither starts while an app reads a password, and a password field that opens later ends them.
- After Command+X with nothing selected, files that reach the clipboard within three seconds without a key, a menu or a change of app, such as from another device, are still moved when you paste them.
- While **Prevent accidental Command+Q** is on, Shift+Command+Q quits the app in front. It does not log you out.
- Every feature was tested in macOS 27 virtual machines. The play key and the microphone were tested with simulated devices.
- **Stop Music from opening** cannot see headphone buttons, so it also quits Music when Siri or a shortcut opens it. Open Music with a click or a key and it stays.
