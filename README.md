# Nitfix

More than 200 small macOS fixes in one menu bar app. Each fix is off until you turn it on.

Cut and paste files in Finder. Close windows from Mission Control. Make the green button fill the screen. Copy text from any part of the screen. The [feature list](docs/features.md) has every fix and its status.

Nitfix is free, open source and collects no data. It needs macOS 27 on Apple silicon.

## Status

This is an early release. Settings marks a feature **Experimental** until someone has watched it work in the running app and recorded the evidence. Experimental features may fail or do nothing. If one misbehaves, turn it off and [open an issue](https://github.com/itsthangtran/nitfix/issues).

## Install

1. Download the Nitfix zip from the [latest release](https://github.com/itsthangtran/nitfix/releases/latest) and open it.
2. Move Nitfix to the Applications folder.
3. Open Nitfix. macOS blocks it, because this release is not notarized by Apple.
4. Open System Settings > Privacy & Security, scroll to the message about Nitfix and click **Open Anyway**.

The app is signed without an Apple Developer ID, so macOS may ask for its permissions again after an update.

## Permissions

Nitfix asks for a permission only when you turn on a feature that needs it. The Permissions page in Settings shows what each one is for.

| Permission | Used for |
| --- | --- |
| Accessibility | Keys, clicks and windows of other apps |
| Screen Recording | Text, code and color capture |
| Full Disk Access | Settings of some Apple apps |
| Automation | Finder and other apps you control with Nitfix |

System Settings gives Accessibility another name in newer versions of macOS: "Device Control and Data Access" in 27.2.1 and "System & App Protection Override" in 27.3. Nitfix shows the name that your Mac uses.

macOS may also say that Nitfix wants to "bypass the system private window picker". It asks this about apps that capture a part of the screen you choose, and it asks again from time to time.

## Build

You need Xcode 27.3, Rust from [rustup](https://rustup.rs) and [XcodeGen](https://github.com/yonaskolb/XcodeGen).

```sh
brew install xcodegen
git clone https://github.com/itsthangtran/nitfix
cd nitfix
cargo xtask bundle --sign -
open build/Nitfix.app
```

`cargo xtask check` runs formatting, lints, tests and the crate boundary check.

## How it is built

| Path | Contents |
| --- | --- |
| `catalog/` | Every feature. Settings, Services and the feature list are generated from it. |
| `crates/nitfix-core` | Types with no Apple APIs |
| `crates/nitfix-platform` | The only crate that calls Apple APIs or uses `unsafe` |
| `crates/feat-*` | The features, by area |
| `crates/nitfix-engine` | Runs features on one thread and serves the socket |
| `crates/nitfix-app` | Menu bar and Settings, drawn with [Rune](https://github.com/anomalyco/rune) |
| `apple/` | Finder extension, Shortcuts actions and the Apple Intelligence helper, in Swift |
| `verification/` | Scripts that drive the app in a VM, and the evidence they produced |

## Work on it with coding agents

The repo is set up for [pstack](https://github.com/cursor/plugins/tree/main/pstack), Lauren Tan's skills for coding agents. Claude Code offers to install it when you trust the folder. Start a task with `/pstack:poteto-mode`.

The order of trust is types and crate boundaries first, then lints and tests, then proof in the running app. The [verify-nitfix skill](.claude/skills/verify-nitfix/SKILL.md) starts a disposable macOS VM and drives Nitfix like a person would.

## Thanks

The feature set is inspired by [Supercharge](https://sindresorhus.com/supercharge) by Sindre Sorhus, a polished paid app worth buying. Nitfix is an independent project that shares no code with it. The event format for switching Spaces was learned from InstantSpaceSwitcher.

## License

[MIT](LICENSE)
