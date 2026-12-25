//! Plays the short sounds that macOS and the user keep in `Library/Sounds`.

use crate::{main_thread, paths};
use anyhow::{Result, bail};
use objc2::{AllocAnyThread, rc::Retained};
use objc2_app_kit::NSSound;
use objc2_foundation::NSString;
use std::{cell::RefCell, collections::BTreeMap, path::PathBuf};

const TYPES: [&str; 6] = ["aiff", "aif", "wav", "caf", "m4a", "mp3"];

/// Sound names and their files. The user's own sounds win over system sounds of the same name.
pub fn all() -> BTreeMap<String, PathBuf> {
    let folders = [
        PathBuf::from("/System/Library/Sounds"),
        PathBuf::from("/Library/Sounds"),
        paths::home().join("Library/Sounds"),
    ];
    let files = folders
        .iter()
        .filter_map(|folder| folder.read_dir().ok())
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()));
    files
        .filter(|file| file.extension().is_some_and(|kind| TYPES.iter().any(|known| kind.eq_ignore_ascii_case(known))))
        .filter_map(|file| Some((file.file_stem()?.to_str()?.to_owned(), file)))
        .collect()
}

thread_local!(static PLAYING: RefCell<Option<Retained<NSSound>>> = const { RefCell::new(None) });

/// Starts a sound from [`all`] and ends the one before it.
pub fn play(name: &str) -> Result<()> {
    let Some(file) = all().remove(name) else { bail!("The sound {name} does not exist") };
    main_thread::run(move || {
        let path = NSString::from_str(&file.to_string_lossy());
        let sound = NSSound::initWithContentsOfFile_byReference(NSSound::alloc(), &path, true);
        PLAYING.with_borrow_mut(|playing| {
            if let Some(old) = playing.take() {
                old.stop();
            }
            if let Some(sound) = sound {
                sound.play();
                *playing = Some(sound);
            }
        });
    });
    Ok(())
}

pub fn stop() {
    main_thread::run(|| {
        if let Some(sound) = PLAYING.with_borrow_mut(Option::take) {
            sound.stop();
        }
    });
}
