# Work on Nitfix

## Build

You need Xcode 27.3 and Rust from [rustup](https://rustup.rs).

```sh
git clone https://github.com/itsthangtran/nitfix
cd nitfix
cargo xtask bundle --sign -
open build/Nitfix.app
```

`cargo xtask check` runs formatting, lints, tests, the crate boundary check, and `cargo xtask contract`, which checks that Rust and Swift agree on the JSON between them.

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

The order of trust is types and crate boundaries first, then lints and tests, then proof in the running app. The [verify-nitfix skill](../.claude/skills/verify-nitfix/SKILL.md) starts a disposable macOS VM and drives Nitfix like a person would.

## Pictures in the README

`verification/scripts/clips/make.sh` films the real app in the VM and makes the clips in `docs/images` from it. Run it again when something in a clip looks different. `assets/render.sh` makes the icons.

Two pictures are made by hand: `open-anyway.png` from screenshots of the first launch, and `social.png`, which GitHub shows when someone shares the link. Upload that one in the settings of the repository.
