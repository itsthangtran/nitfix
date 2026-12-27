<div align="center">

<img src="assets/app-icon.svg" width="128" alt="Nitfix icon: a key of a keyboard with an orange plaster on it">

# Nitfix

**Fix the small things in macOS that annoy you every day.**

Pick the fixes you want, turn them on, done. Free and open source.

[![Download for Mac](docs/images/download.svg)](https://github.com/itsthangtran/nitfix/releases/latest)

macOS 27 · Apple silicon · collects no data

<img src="docs/images/cut-paste.gif" width="760" alt="In Finder, Command+X cuts a file in one folder and Command+V moves it to another folder">

*Command+X and Command+V move files in Finder, just as they move text.*

</div>

## See it work

<table>
<tr>
<td width="33%" valign="top"><img src="docs/images/copy-text.gif" alt="Dragging over a picture copies the text in it, which is then pasted into a document"><br><b>Copy text from anything on the screen</b><br>Pictures, videos, error messages.</td>
<td width="33%" valign="top"><img src="docs/images/green-button.gif" alt="A click on the green button makes a window fill the screen, and another click brings back its old size"><br><b>The green button fills the screen</b><br>No new Space. Click again for the old size.</td>
<td width="33%" valign="top"><img src="docs/images/cat-mode.gif" alt="Cat mode shows a message that the keyboard, trackpad and mouse are locked, and typing does nothing until Command is pressed six times"><br><b>Cat mode</b><br>Locks keyboard, trackpad and mouse. The screen stays visible.</td>
</tr>
</table>

## What it does

**Fixes**

- Cut and paste files in Finder with Command+X and Command+V
- Make an empty text file in Finder with Option+N
- No more apps lost to an accidental Command+Q
- Click the Dock icon of the app you are using to hide it
- Minimized windows come back when you switch to their app
- The play key no longer opens Music
- Apps quit when you close their last window
- The green button fills the screen instead of opening a new Space

**In the menu bar:** keep the Mac awake, mute the microphone, next sound output, clear all notifications, eject all disks, show or hide desktop icons, Cleaning mode for wiping the Mac, Cat mode for a cat or child nearby.

**On the screen:** copy text, scan QR codes, pick a color, copy new screenshots, open new screenshots for markup.

That is the whole app: [21 features](docs/features.md), each one [tested in the running app](verification/evidence). Turn a fix off or quit Nitfix, and your Mac works as it did before, apart from [two things you undo yourself](#good-to-know).

## Install

1. Download the zip from the [latest release](https://github.com/itsthangtran/nitfix/releases/latest), open it and move Nitfix to the Applications folder.
2. Open Nitfix. **macOS blocks it the first time**, because this free app is not notarized by Apple. Click **Done**, not the blue button.
3. Open System Settings > Privacy & Security, scroll down to Security and click **Open Anyway**. macOS asks once more: click **Open Anyway** again and enter your password.
4. Choose your fixes and click **Turn on**. Nothing on your Mac changes before that.

<img src="docs/images/open-anyway.png" width="760" alt="Step 2: the message that Nitfix was not opened, with the Done button marked. Step 3: Privacy &amp; Security in System Settings, with the Open Anyway button marked">

Rather not trust a download? [Build it yourself](docs/development.md#build) from this code.

After an update, step 3 is needed again. Your choices and permissions stay.

## Permissions

| Permission | Used for |
| --- | --- |
| Accessibility | Keys, clicks and windows of other apps |
| Screen Recording | Copying text and scanning codes on the screen |
| Automation | Making files in Finder |

System Settings gives Accessibility another name in newer versions of macOS: "Device Control and Data Access" in 27.2.1 and "System & App Protection Override" in 27.3. Nitfix shows the name that your Mac uses.

macOS may also say that Nitfix wants to "bypass the system private window picker". It asks this about apps that capture a part of the screen you choose, and it asks again from time to time.

## Good to know

- A muted microphone stays muted and hidden desktop icons stay hidden until you undo them.
- **Cleaning mode** and **Cat mode** end when you press Command six times. Cleaning mode also ends by itself after 10 minutes, and Cat mode after 2 hours. Neither starts while an app reads a password, and a password field that opens later ends them.
- These modes cannot block the power button or Touch ID, which can lock the screen and so end the mode. They do not protect your Mac from other people: use Control+Command+Q for that.

## Help and ideas

Something does not work, or macOS annoys you with something else? [Open an issue](https://github.com/itsthangtran/nitfix/issues). To change the code, start with [Work on Nitfix](docs/development.md).

[MIT license](LICENSE)
