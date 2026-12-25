# Screenshots

Scripts: `verification/scripts/screenshots/{preview,files,latest,archive}.sh`. Run several in one lease with `verification/scripts/media/batch.sh screenshots/preview.sh screenshots/latest.sh`.

- Shift-Command-3 through `media/drive.swift` is the real entry point. The `screencapture` tool shows no thumbnail.
- The thumbnail is a `screencaptureui` window with a single button that fills it. The preview has a Done button; with the markup tools it also has Sketch.
- A thumbnail delays the file by about five seconds. Set `show-thumbnail` to false when a script only needs the file.
- Kill `screencaptureui` before a run. A preview left open by an earlier lease looks like a failure.
- `screenshot-archive` moves the guest clock 31 days ahead and back, because the date added cannot be written.
- `screenshot-ai-naming` needs Apple Intelligence, which the VM does not have.
