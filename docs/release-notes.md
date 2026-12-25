Shortcuts actions now follow your choices, and many features are fixed.

We have now watched 262 features work in the running app. The other 34 are marked **Experimental** in Settings: they are written, but nobody has proven them yet. The [feature list](https://github.com/itsthangtran/nitfix/blob/main/docs/features.md) shows which is which.

## Fixed

- **Shortcuts:** a choice such as On or Off, or an app, now reaches the action. Actions that return files return them. An action that gets no files says so.
- **After a crash:** Nitfix undoes what a feature changed, even when that feature is now missing a permission. Before this, the Dock could stay hidden.
- **Lost input:** when macOS closes Nitfix's connection to the keyboard and mouse, Nitfix connects again.
- **App in front:** Nitfix could be wrong about which app is in front, so toggling Finder or Terminal did nothing.
- **Quit apps when the last window closes** works for apps that keep a closed window in memory.
- **Restore minimized windows** leaves windows on other Spaces alone.
- **Focus on scroll** brings the window to the front every time.
- **Failed actions** that work in the background now show a message.
- **Mute Quick Look** really mutes.
- **Stop dragging text** no longer gets in the way of a Control-click, and no longer holds up TextEdit.
- **Clear recent items** also empties the open menu.
- **Copy mail links** and **Navigate Safari with Delete** work again on macOS 27.

## Changed

- Clicking a Nitfix service that is off now tells you so and opens its page in Settings.
- Keeping the Dock from appearing, automatic column widths, and copying links from Mail and Notes no longer ask for Accessibility.

## Install

You need macOS 27 on a Mac with Apple silicon.

1. Quit Nitfix if it is running.
2. Download `Nitfix-0.1.2.zip` below, open it, and move Nitfix to the Applications folder.
3. Open Nitfix. macOS blocks it, because this release is not notarized by Apple.
4. Open System Settings > Privacy & Security, scroll to the message about Nitfix and click **Open Anyway**.

macOS may ask for permissions again after the update. To check the download, run `shasum -a 256 Nitfix-0.1.2.zip` and compare the result with the `.sha256` file.

## Known limits

- If you made a shortcut with an older version, choose its options again. Choices are now text.
- macOS may ask for permission each time a shortcut uses a Nitfix action.
- A shortcut cannot close a Weather or Now Playing window that you opened by hand. It opens the window again.
- Features that need a trackpad, a real keyboard, AirDrop, an Apple Account or Apple Intelligence are untested, because testing happened in virtual machines.
