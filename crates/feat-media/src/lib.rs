//! Capture, screenshots, audio and clipboard.

mod capture;
mod clipboard;
mod color;
mod jobs;
mod levels;
mod mic;
mod music;
mod options;
mod quicklook;
mod shots;
mod sound;
mod sound_menu;
mod state;

use nitfix_core::Feature;

pub fn features() -> Vec<Box<dyn Feature>> {
    // Runs before any switch or permission is looked at, so a crash cannot leave the
    // microphone muted.
    mic::unmute_left_behind();
    vec![
        Box::new(capture::Capture(capture::Job::Text)),
        Box::new(capture::Capture(capture::Job::Translate)),
        Box::new(capture::Capture(capture::Job::ScreenCodes)),
        Box::new(capture::Capture(capture::Job::ClipboardCodes)),
        Box::new(color::PickColor),
        Box::new(shots::naming::Naming::default()),
        Box::new(shots::copy::Copy::default()),
        Box::new(shots::preview::Preview::new(shots::preview::Aim::MarkupTools)),
        Box::new(shots::preview::Preview::new(shots::preview::Aim::OpenPreview)),
        Box::new(shots::Pointer),
        Box::new(shots::archive::Archive::default()),
        Box::new(shots::latest::Latest),
        Box::new(music::BlockMusic::default()),
        Box::new(music::MediaKeys::default()),
        Box::new(quicklook::MutePreviews::default()),
        Box::new(sound::VolumeLimit),
        Box::new(sound_menu::Inputs::default()),
        Box::new(sound_menu::IconByMute::default()),
        Box::new(mic::MuteWhileTyping::default()),
        Box::new(sound::ToggleMute),
        Box::new(mic::ToggleMic::default()),
        Box::new(sound::Cycle(nitfix_platform::audio::Direction::Output)),
        Box::new(sound::Cycle(nitfix_platform::audio::Direction::Input)),
        Box::new(clipboard::AutoClear::default()),
        Box::new(clipboard::NoUniversalClipboard),
        Box::new(clipboard::Clear),
    ]
}

#[cfg(test)]
mod tests {
    use nitfix_core::{CATALOG, Group};
    use std::collections::BTreeSet;

    #[test]
    fn every_row_of_the_four_groups_is_built_once() {
        let groups = [Group::ScreenCapture, Group::Screenshots, Group::Audio, Group::Clipboard];
        let wanted: BTreeSet<_> = CATALOG.iter().filter(|row| groups.contains(&row.group)).map(|row| row.id).collect();
        let built: Vec<_> = super::features().iter().map(|feature| feature.id()).collect();
        assert_eq!(built.len(), wanted.len());
        assert_eq!(built.into_iter().collect::<BTreeSet<_>>(), wanted);
    }
}
