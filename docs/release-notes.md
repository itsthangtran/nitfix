The first release of Nitfix: 296 small macOS fixes in one menu bar app, free and open source. Everything is off until you turn it on.

**This is an early release.** We have watched 182 features work in the running app. The other 114 are marked **Experimental** in Settings: they are written, but nobody has proven them yet. The [feature list](https://github.com/itsthangtran/nitfix/blob/v0.1.0/docs/features.md) shows which is which.

## Install

You need macOS 27 on a Mac with Apple silicon.

1. Download `Nitfix-0.1.0.zip` below, open it, and move Nitfix to the Applications folder.
2. Open Nitfix. macOS blocks it, because this release is not notarized by Apple.
3. Open System Settings > Privacy & Security, scroll to the message about Nitfix and click **Open Anyway**.

To check the download, run `shasum -a 256 Nitfix-0.1.0.zip` and compare the result with the `.sha256` file.

## Known limits

- Shortcuts actions are experimental. Actions with a choice, such as On or Off, may ignore it and use their default.
- Features that need a trackpad, a real keyboard, AirDrop or Apple Intelligence are untested, because testing happened in virtual machines.
- macOS may ask for permissions again after an update.
