Nitfix is now a small app: 23 features instead of 296, and all of them work right after you turn them on and allow what macOS asks.

## Before you update from 0.1

This version removes most features of 0.1, so it cannot undo what they changed. **In your old version, turn off the features you use, then quit Nitfix.** After that, install this one.

Shortcuts actions and Services are gone. So are most options of the features that stayed: **Quit apps with their last window** now quits on every close (you can name exceptions), **Eject all disks** ejects every disk, and **Prevent accidental Command+Q** covers every app. If you need one of them, stay on [0.1.2](https://github.com/itsthangtran/nitfix/releases/tag/v0.1.2).

## New

- **One first screen.** Choose the fixes you want and click **Turn on**. Nothing on your Mac changes before that.
- **One window.** Every feature on one page, with a button for each permission that is missing.
- **Open new screenshots for markup** always shows the drawing tools.

## What is in it

- **Fixes:** cut and paste files in Finder, Option+N for a new text file, no accidental Command+Q, hide an app from the Dock, bring back minimized windows, stop Music from opening, quit apps with their last window, green button fills the screen.
- **Menu bar:** keep the Mac awake, mute the microphone, next sound output, clear all notifications, eject all disks, show desktop icons.
- **Screen capture:** copy text, scan a code, pick a color, copy new screenshots, open new screenshots for markup.
- **Finder menu:** Open in Terminal, Open in a code editor, Copy path, New text file.

## Install

You need macOS 27 on a Mac with Apple silicon.

1. Quit Nitfix if it is running.
2. Download `Nitfix-0.2.0.zip` below, open it, and move Nitfix to the Applications folder.
3. Open Nitfix. macOS blocks it, because this release is not notarized by Apple.
4. Open System Settings > Privacy & Security, scroll to the message about Nitfix and click **Open Anyway**.

macOS may ask for permissions again after the update. To check the download, run `shasum -a 256 Nitfix-0.2.0.zip` and compare the result with the `.sha256` file.

## Known limits

- While **Prevent accidental Command+Q** is on, Shift+Command+Q quits the app in front. It does not log you out.
- Every feature was tested in macOS 27 virtual machines. The play key and the microphone were tested with simulated devices.
- **Stop Music from opening** cannot see headphone buttons, so it also quits Music when Siri or a shortcut opens it. Open Music with a click or a key and it stays.
