# Shortcuts actions

`verification/scripts/shortcuts/run.sh [action...]` makes one shortcut per action and runs it with `shortcuts run`. Name actions without `intent.`, a few per lease.

## Gotchas

- `shortcuts sign` needs an Apple Account, so `make.py` writes the Shortcuts library database of the VM. Never point it at a person's Mac.
- `shortcuts run <name>` does not find generated shortcuts. The script passes their identifiers.
- Every run asks "Allow … to run actions from Nitfix?". The script clicks Allow, as a person would. Without an answer the run hangs.
- `linkd` logs "Failed to generate bundleIdentity" for ad-hoc builds. The actions are still listed.
- The extension process survives a reinstall and then answers with old code. The script ends it first.
