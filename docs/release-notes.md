Nitfix no longer adds items to the Finder menu, because macOS does most of the same.

## Removed

- **Copy path:** select the file and press Option+Command+C.
- **Open in Terminal:** right-click a folder and choose **New Terminal at Folder**.
- **Open in a code editor:** right-click a file and choose **Open With**. macOS has no such item for a folder, so drag the folder onto the editor in the Dock.
- **New text file:** press Option+N in Finder. This stays in Nitfix: turn on **New text file with Option+N** under Fixes.

Nitfix also no longer has a Finder extension, so there is one permission less to give.

## Before you update

**From 0.2.1 or later:** nothing to do. Your other choices, shortcuts and permissions stay.

**From 0.2.0:** you have to give the permissions once more. If Nitfix is already on in System Settings > Privacy & Security but still asks for a permission, select Nitfix there, remove it with the minus button, and give the permission again.

**From 0.1:** in your old version, turn off the features you use, then quit Nitfix. After that, install this one. [The 0.2.0 notes](https://github.com/itsthangtran/nitfix/releases/tag/v0.2.0) say what was removed.

## What is in it

- **Fixes:** cut and paste files in Finder, Option+N for a new text file, no accidental Command+Q, hide an app from the Dock, bring back minimized windows, stop Music from opening, quit apps with their last window, green button fills the screen.
- **Menu bar:** keep the Mac awake, mute the microphone, next sound output, clear all notifications, eject all disks, show desktop icons.
- **Screen capture:** copy text, scan a code, pick a color, copy new screenshots, open new screenshots for markup.

## Install

You need macOS 27 on a Mac with Apple silicon.

1. Quit Nitfix if it is running.
2. Download `Nitfix-0.4.0.zip` below, open it, and move Nitfix to the Applications folder.
3. Open Nitfix. macOS blocks it, because this release is not notarized by Apple.
4. Open System Settings > Privacy & Security, scroll to the message about Nitfix and click **Open Anyway**.

To check the download, run `shasum -a 256 Nitfix-0.4.0.zip` and compare the result with the `.sha256` file.

## Known limits

- While **Prevent accidental Command+Q** is on, Shift+Command+Q quits the app in front. It does not log you out.
- Every feature was tested in macOS 27 virtual machines. The play key and the microphone were tested with simulated devices.
- **Stop Music from opening** cannot see headphone buttons, so it also quits Music when Siri or a shortcut opens it. Open Music with a click or a key and it stays.
