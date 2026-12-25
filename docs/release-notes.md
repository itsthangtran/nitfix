A fix for the menu bar menu, and more proven features.

We have now watched 202 features work in the running app. The other 94 are marked **Experimental** in Settings: they are written, but nobody has proven them yet. The [feature list](https://github.com/itsthangtran/nitfix/blob/main/docs/features.md) shows which is which.

## Fixed

- The menu bar menu often closed at once when you clicked the icon with Settings in front.
- Shortcuts actions ignored choices such as On or Off, and apps. Choices are now text: pick one from the list or type it. Pick them again in shortcuts you made with 0.1.0.
- Shortcuts actions that return files returned nothing.
- Actions sometimes took the app you had just left for the front app.

## Install

You need macOS 27 on a Mac with Apple silicon.

1. Quit Nitfix if it is running.
2. Download `Nitfix-0.1.1.zip` below, open it, and move Nitfix to the Applications folder.
3. Open Nitfix. macOS blocks it, because this release is not notarized by Apple.
4. Open System Settings > Privacy & Security, scroll to the message about Nitfix and click **Open Anyway**.

macOS may ask for permissions again after the update. To check the download, run `shasum -a 256 Nitfix-0.1.1.zip` and compare the result with the `.sha256` file.

## Known limits

- macOS may ask each time whether a shortcut may run Nitfix actions.
- That question closes an open Weather or Now Playing window, so their Shortcuts actions can open the window but not close it.
- Features that need a trackpad, a real keyboard, AirDrop or Apple Intelligence are untested, because testing happened in virtual machines.
- Cut and paste in ForkLift is untested.
