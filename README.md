# Nitfix

Fixes a few things in macOS that annoy people every day. Works right after you turn it on and allow what macOS asks.

**It fixes**

- Cut and paste files in Finder with Command+X and Command+V
- Make an empty text file in Finder with Option+N
- No more apps lost to an accidental Command+Q
- Click the Dock icon of the app you are using to hide it
- Minimized windows come back when you switch to their app
- The play key no longer opens Music
- Apps quit when you close their last window
- The green button fills the screen instead of opening a new Space

**It adds to the menu bar:** keep the Mac awake, mute the microphone, next sound output, clear all notifications, eject all disks, show or hide desktop icons, lock everything while you wipe the Mac (Cleaning mode) or while a cat or child is near (Cat mode).

**It captures the screen:** copy text from any part of it, scan QR codes, pick a color, copy new screenshots, open new screenshots for markup.

That is the whole app: [21 features](docs/features.md). Nitfix is free, open source and collects no data. It needs macOS 27 on Apple silicon.

## Install

1. Download the Nitfix zip from the [latest release](https://github.com/itsthangtran/nitfix/releases/latest) and open it.
2. Move Nitfix to the Applications folder.
3. Open Nitfix. macOS blocks it, because this release is not notarized by Apple.
4. Open System Settings > Privacy & Security, scroll to the message about Nitfix and click **Open Anyway**.
5. Choose the fixes you want and click **Turn on**. Nothing on your Mac changes before that.

Every release since 0.2.1 has the same signature, so macOS keeps the permissions you gave when you update. It is not an Apple Developer ID, so step 4 is needed after each update.

## Permissions

| Permission | Used for |
| --- | --- |
| Accessibility | Keys, clicks and windows of other apps |
| Screen Recording | Copying text and scanning codes on the screen |
| Automation | Making files in Finder |

System Settings gives Accessibility another name in newer versions of macOS: "Device Control and Data Access" in 27.2.1 and "System & App Protection Override" in 27.3. Nitfix shows the name that your Mac uses.

macOS may also say that Nitfix wants to "bypass the system private window picker". It asks this about apps that capture a part of the screen you choose, and it asks again from time to time.

When you turn a fix off or quit Nitfix, your Mac works as it did before. Two menu actions last until you undo them: a muted microphone stays muted, and hidden desktop icons stay hidden.

**Cleaning mode** and **Cat mode** end when you press Command six times. Cleaning mode also ends by itself after 10 minutes, and Cat mode after 2 hours. They cannot block the power button or Touch ID, which can lock the screen and so end the mode. They do not protect your Mac from other people: use Control+Command+Q for that.

## Build

You need Xcode 27.3 and Rust from [rustup](https://rustup.rs).

```sh
git clone https://github.com/itsthangtran/nitfix
cd nitfix
cargo xtask bundle --sign -
open build/Nitfix.app
```

`cargo xtask check` runs formatting, lints, tests and the crate boundary check.

## How it is built

| Path | Contents |
| --- | --- |
| `catalog/` | Every feature. The app and the feature list are generated from it. |
| `crates/nitfix-core` | Types with no Apple APIs |
| `crates/nitfix-platform` | The only crate that calls Apple APIs or uses `unsafe` |
| `crates/nitfix-features` | The features |
| `crates/nitfix-engine` | Runs features on one thread |
| `crates/nitfix-app` | What the menu and the windows show, without drawing it |
| `apple/UI` | Draws them with SwiftUI and AppKit |
| `verification/` | Scripts that drive the app in a VM, and the evidence they produced |

## Work on it with coding agents

The repo is set up for [pstack](https://github.com/cursor/plugins/tree/main/pstack), Lauren Tan's skills for coding agents. Claude Code offers to install it when you trust the folder. Start a task with `/pstack:poteto-mode`.

The order of trust is types and crate boundaries first, then lints and tests, then proof in the running app. The [verify-nitfix skill](.claude/skills/verify-nitfix/SKILL.md) starts a disposable macOS VM and drives Nitfix like a person would.

## Thanks

Many of these ideas come from [Supercharge](https://sindresorhus.com/supercharge) by Sindre Sorhus, a polished paid app that does far more. Nitfix is an independent project that shares no code with it.

Nitfix 0.1 had 296 features. The [last version of it](https://github.com/itsthangtran/nitfix/tree/v0.1.2) stays available as source.

## License

[MIT](LICENSE)
