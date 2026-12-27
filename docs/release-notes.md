Nitfix has a new icon: a key of a keyboard with a plaster on it. You see it in the Applications folder and in the menu bar. The features work as in 0.5.0.

The [page of the project](https://github.com/itsthangtran/nitfix) now shows clips of the app at work, and pictures of the steps to open it the first time.

## Update

Quit Nitfix, then replace it with this version. Your choices, shortcuts and permissions stay. Finder may show the old icon for a while.

## What is in it

- **Fixes:** cut and paste files in Finder, Option+N for a new text file, no accidental Command+Q, hide an app from the Dock, bring back minimized windows, stop Music from opening, quit apps with their last window, green button fills the screen.
- **Menu bar:** keep the Mac awake, mute the microphone, next sound output, clear all notifications, eject all disks, show desktop icons, Cleaning mode, Cat mode.
- **Screen capture:** copy text, scan a code, pick a color, copy new screenshots, open new screenshots for markup.

## Install

You need macOS 27 on a Mac with Apple silicon.

1. Quit Nitfix if it is running.
2. Download `Nitfix-0.5.1.zip` below, open it, and move Nitfix to the Applications folder.
3. Open Nitfix. macOS blocks it, because this release is not notarized by Apple. Click **Done**.
4. Open System Settings > Privacy & Security, scroll down to Security and click **Open Anyway**, then **Open Anyway** again, and enter your password.

To check the download, run `shasum -a 256 Nitfix-0.5.1.zip` and compare the result with the `.sha256` file.

## Known limits

- **Cleaning mode** and **Cat mode** cannot block the power button or Touch ID, which can lock the screen and so end the mode. Caps Lock may turn on while you wipe. Neither starts while an app reads a password, and a password field that opens later ends them.
- While **Prevent accidental Command+Q** is on, Shift+Command+Q quits the app in front. It does not log you out.
- Every feature was tested in macOS 27 virtual machines. The play key and the microphone were tested with simulated devices.
- **Stop Music from opening** cannot see headphone buttons, so it also quits Music when Siri or a shortcut opens it. Open Music with a click or a key and it stays.
