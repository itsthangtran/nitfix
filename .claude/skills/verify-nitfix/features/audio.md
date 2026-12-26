# Audio

Scripts: `verification/scripts/audio/{sound,cycle,lock,quicklook,inputs,microphone,typing,music,players}.sh`.

- The guest has one output and no input. `drive.swift second-output` adds an aggregate output for `cycle-audio-output`.
- `MenuBarAgent` owns the menu bar icons; `ControlCenter` owns the menu that opens.
- Quick Look shows its mute button to accessibility only once the pointer was over the movie, so Nitfix rests the pointer there for a moment. A cold Quick Look shows an info card without sound: wait for the movie view, or silence proves nothing.
- `quicklook`, `inputs`, `microphone` and `typing` install the BlackHole loopback driver with `loopback_on` and remove it again. Left behind, it keeps `coreaudiod` busy and slows the lane down. `toggle-mic-mute` and `mute-mic-while-typing` pass with it as simulated.
- The mute sound plays only when Nitfix's Microphone permission matches the current build. After a rebuild `afplay` hangs instead, so call `grant Microphone` first. Listen on a device other than the muted one.
- `music.sh` gives Music a library and proves playback. `players.sh` installs the real Spotify; without accounts neither Spotify nor Podcasts plays.
- Podcasts comes to the front when a media command reaches it while it starts, and Spotify always does. Check the app in front some seconds after a cold start.
- A player killed within 12 s of its launch can open again, because the first command is still being tried.
