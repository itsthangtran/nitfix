---
name: verify-nitfix
description: Proves Nitfix features by driving the real app in a disposable macOS 27 VM. Use after any behavior change, before marking a feature verified, or when a feature misbehaves.
---

# Verify Nitfix

Nitfix changes Finder, the Dock, input and system settings. Never drive it on a person's Mac without them present.

## Launch

```sh
tools/build.sh cargo xtask bundle --sign -
tools/vm.sh golden   # once per machine, about five minutes
tools/vm.sh up a     # fresh clone of lane a, installs build/Nitfix.app, waits for a reply
tools/vm.sh install a  # replace the app after a rebuild
```

macOS allows two running VMs, so the lanes are `a` and `b`. Agents share them through leases:

```sh
tools/vm.sh lease b verification/scripts/lib/guest.sh finder/run.py finder-cut-paste
```

A lease waits for the lane, installs this worktree's bundle with clean settings, runs the script in the guest and copies `$OUT` to `verification/runs/`. Put everything a run needs in the script, restore what it changes, and keep one lease under five minutes. The tool stops a script at 280 seconds; never wrap `lease` in your own `timeout`, because that counts the queue and frees the lane too early. Think, edit and build outside the lease.

## Doctor

`tools/vm.sh doctor a` prints the macOS version, app version, pid and permissions. Run it first when anything looks off.

## Drive

- Turn a feature on with `tools/vm.sh ctl a enable <slug>`, then use the feature as a person does: real keys, clicks and menus.
- `tools/vm.sh exec a osascript -e 'tell application "System Events" to keystroke "x" using command down'` sends keys through the window server, so the event tap sees them.
- `ctl a run <slug>` is a real entry point only for menu actions. It does not prove a hotkey.
- Read the gotchas in `features/`.

## Evidence

Capture the state before, the action, and the state after. Check side effects such as files, defaults and processes, not only the screen. Turn the feature off and confirm that macOS behaves as before.

Write `verification/evidence/<slug>.json` with `commit`, `macos`, `env` (`vm`, `hardware`, or `simulated` when a stand-in took the place of a device; the first step then names the stand-in), `steps`, `observed` and `artifacts`. `verification/scripts/run.sh` writes it for Python scripts; write the others by hand. Look at the screenshots, and never keep evidence for a run you did not watch pass. Raw captures stay in `verification/runs/`, which Git ignores.

`cargo xtask dist` and `notarize` refuse evidence from before the last change in `crates`, `apple` or `catalog`. A new version of a dependency also changes the app, but nothing checks that: verify again after one.

SIP is off and permissions are granted in the VM. A pass there says nothing about permission prompts.

## Cleanup

`tools/vm.sh down a`. Evidence stays in the repo.
