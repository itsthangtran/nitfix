//! Screen capture, screenshots, sound and the microphone.

mod capture;
mod color;
mod mic;
mod music;
mod shots;
mod sound;
mod state;

use nitfix_core::Feature;

pub fn features() -> Vec<Box<dyn Feature>> {
    vec![
        Box::new(capture::Capture(capture::Job::Text)),
        Box::new(capture::Capture(capture::Job::Codes)),
        Box::new(color::PickColor),
        Box::new(shots::copy::Copy::default()),
        Box::new(shots::preview::Preview::default()),
        Box::new(music::BlockMusic::default()),
        Box::new(mic::ToggleMic),
        Box::new(sound::CycleOutput),
    ]
}
