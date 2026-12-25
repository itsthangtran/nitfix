# Audio

Scripts: `verification/scripts/audio/{sound,cycle,lock,quicklook,menu}.sh`.

- The guest has one output and no input. `drive.swift second-output` adds an aggregate output for `cycle-audio-output`.
- `MenuBarAgent` owns the menu bar icons; `ControlCenter` owns the menu that opens.
- Quick Look shows its mute button to accessibility only while the pointer is over the movie. Without it Nitfix silences the process, which nothing in the guest can hear, so that path needs a real Mac.
- `sound-menu-inputs`, `cycle-audio-input`, `toggle-mic-mute` and `mute-mic-while-typing` need an input device.
- `block-music-launch` and `media-keys-target` need Music with a library.
