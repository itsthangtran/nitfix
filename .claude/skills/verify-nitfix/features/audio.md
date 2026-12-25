# Audio

Scripts: `verification/scripts/audio/{sound,cycle,lock,quicklook,inputs,typing,music}.sh`.

- The guest has one output and no input. `drive.swift second-output` adds an aggregate output for `cycle-audio-output`.
- `MenuBarAgent` owns the menu bar icons; `ControlCenter` owns the menu that opens.
- Quick Look shows its mute button to accessibility only once the pointer was over the movie, so Nitfix rests the pointer there for a moment. A cold Quick Look shows an info card without sound: wait for the movie view, or silence proves nothing.
- `quicklook`, `inputs` and `typing` install the BlackHole loopback driver with `loopback_on` and remove it again. Left behind, it keeps `coreaudiod` busy and slows the lane down. `toggle-mic-mute` and `mute-mic-while-typing` pass with it, but stay on the hardware lane until a real microphone was tried.
- `block-music-launch` and `media-keys-target` need Music with a library.
