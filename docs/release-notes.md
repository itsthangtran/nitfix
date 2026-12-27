Settings is now a standard macOS settings window. The features are the same as in 0.2.

## New

- **Four tabs: General, Fixes, Menu and Finder.** macOS draws every switch, menu and button itself, in light and dark.
- **Shortcuts sit next to their action.** Click **Record shortcut** and press the keys. Delete removes a shortcut.
- **Extra settings sit below their feature,** so there is no Options button any more.
- **General lists the permissions,** with a button for each one that is missing.

## Before you update

**From 0.2.1:** nothing to do. Your choices, shortcuts and permissions stay.

**From 0.2.0:** you have to give the permissions once more. If Nitfix is already on in System Settings > Privacy & Security but still asks for a permission, select Nitfix there, remove it with the minus button, and give the permission again.

**From 0.1:** in your old version, turn off the features you use, then quit Nitfix. After that, install this one. [The 0.2.0 notes](https://github.com/itsthangtran/nitfix/releases/tag/v0.2.0) say what was removed.

## What is in it

- **Fixes:** cut and paste files in Finder, Option+N for a new text file, no accidental Command+Q, hide an app from the Dock, bring back minimized windows, stop Music from opening, quit apps with their last window, green button fills the screen.
- **Menu bar:** keep the Mac awake, mute the microphone, next sound output, clear all notifications, eject all disks, show desktop icons.
- **Screen capture:** copy text, scan a code, pick a color, copy new screenshots, open new screenshots for markup.
- **Finder menu:** Open in Terminal, Open in a code editor, Copy path, New text file.

## Install

You need macOS 27 on a Mac with Apple silicon.

1. Quit Nitfix if it is running.
2. Download `Nitfix-0.3.0.zip` below, open it, and move Nitfix to the Applications folder.
3. Open Nitfix. macOS blocks it, because this release is not notarized by Apple.
4. Open System Settings > Privacy & Security, scroll to the message about Nitfix and click **Open Anyway**.

To check the download, run `shasum -a 256 Nitfix-0.3.0.zip` and compare the result with the `.sha256` file.

## Known limits

- While **Prevent accidental Command+Q** is on, Shift+Command+Q quits the app in front. It does not log you out.
- Every feature was tested in macOS 27 virtual machines. The play key and the microphone were tested with simulated devices.
- **Stop Music from opening** cannot see headphone buttons, so it also quits Music when Siri or a shortcut opens it. Open Music with a click or a key and it stays.
