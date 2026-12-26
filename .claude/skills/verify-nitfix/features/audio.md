# Audio

Scripts: `verification/scripts/audio/{cycle,microphone,music}.sh`.

- The guest has one output and no input. `drive.swift second-output` adds an aggregate output for `cycle-audio-output`.
- `microphone.sh` installs the BlackHole loopback driver with `loopback_on` and removes it again. Left behind, it keeps `coreaudiod` busy and slows the lane down. A pass with it is simulated.
- A mute by hand stays when Nitfix quits or crashes, and the menu shows it. That is wanted.
- macOS opens Music for the play key up to a few seconds later. `block-music-launch` counts a key for 10 seconds unless a click or key press follows it, so wait 11 seconds between checks.
