# Shortcuts actions

`verification/scripts/shortcuts/run.sh [action...]` makes one shortcut per action and runs it with `shortcuts run`. Name actions without `intent.`, a few per lease.

## Gotchas

- `shortcuts sign` needs an Apple Account, so `make.py` writes the Shortcuts library database of the VM. Never point it at a person's Mac.
- `shortcuts run <name>` does not find generated shortcuts. The script passes their identifiers.
- Every run asks "Allow … to run actions from Nitfix?", also in the Shortcuts editor. Whether ad-hoc signing is the reason is not known. The script clicks Allow, as a person would. Without an answer the run hangs.
- `linkd` logs "Failed to generate bundleIdentity" for ad-hoc builds. The actions are still listed.
- The extension process survives a reinstall and then answers with old code. The script ends it first.
- The process of that question stays in front until the action ends. `apps::frontmost` looks behind it, and menu bar windows open after it.
- Builds with `nitfixctl` skip the questions that Nitfix itself asks (`gate.rs`). Prove that an action asks nothing, or something, with `tools/vm.sh release`.
- Choices are text (`Choice.swift`), because macOS drops `AppEnum` and `AppEntity` values in our extension and uses the default without an error. `pick.sh` picks a choice in the editor by hand.
- Returned files carry their data. The sandbox does not let the extension pass on access to a file it can read, and Shortcuts drops such a file without an error.
- `~/v/media-drive` controls sound devices. Loading `media/lib.sh` again removes the virtual microphones.
- `verification/scripts/system/front-app.sh` checks that Nitfix knows the front app after each of twelve switches.
- Weather and Now Playing: the question, or the click on Allow, closes their open window before the action runs. Nitfix remembers that for a minute, so the next run leaves the window closed. It only knows windows it opened itself: one opened by hand opens again.
- A lease that ends early leaves the virtual microphones installed, and the lane then hangs in anything with sound. Loading `media/lib.sh` once removes them.
- `runningApplications` misses an app for up to about 0.3 seconds after its start and is right after that, unlike the front app. An app that quit is gone at once.
