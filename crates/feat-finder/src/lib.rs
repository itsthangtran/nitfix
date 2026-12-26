//! Finder keys, the Nitfix items in the Finder menu, and ejecting disks.
//!
//! Input filters never ask Finder anything. They read the focus that [`ctx`] caches, hold a key
//! back when it may get a new meaning, and the engine thread checks Finder once more before it
//! acts. When the check fails, the key goes back to where it was headed.

mod ctx;
mod cut_paste;
mod disks;
mod editors;
mod extension;
mod keys;
mod menu;
mod new_file;
mod terminal;
mod view;

use anyhow::Result;
use nitfix_core::{Feature, FeatureId};
use nitfix_platform::{log, panels};
use std::sync::Arc;

pub fn features() -> Vec<Box<dyn Feature>> {
    let ctx = Arc::new(ctx::Ctx::default());
    vec![
        Box::new(cut_paste::CutPaste::new(ctx.clone())),
        Box::new(new_file::NewFile::new(ctx)),
        Box::new(disks::EjectAll),
        Box::new(terminal::ITEM),
        Box::new(editors::ITEM),
        Box::new(menu::COPY_PATH),
        Box::new(new_file::ITEM),
    ]
}

/// Runs slow work off the engine thread and tells the user when it fails.
fn in_background(id: FeatureId, work: impl FnOnce() -> Result<()> + Send + 'static) -> Result<()> {
    std::thread::Builder::new().name("nitfix-finder-work".into()).spawn(move || {
        if let Err(problem) = work() {
            log::error(format_args!("{}: {problem:#}", id.slug()));
            panels::failure(&format!("{} did not work", id.descriptor().title), &problem);
        }
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use nitfix_core::{CATALOG, Group};
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU32, Ordering},
    };

    /// A folder that is removed after the test.
    pub struct Scratch(pub PathBuf);

    impl Scratch {
        pub fn new() -> Self {
            static COUNT: AtomicU32 = AtomicU32::new(0);
            let name = format!("nitfix-finder-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
            let dir = std::env::temp_dir().join(name);
            fs::create_dir_all(&dir).unwrap();
            Self(dir.canonicalize().unwrap())
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn every_finder_row_of_the_catalog_is_built_once() {
        let mut built: Vec<_> = super::features().iter().map(|feature| feature.id().slug()).collect();
        let mut expected: Vec<_> =
            CATALOG.iter().filter(|row| row.group == Group::FinderMenu).map(|row| row.slug).collect();
        expected.extend(["finder-cut-paste", "option-n-new-file", "eject-all-disks"]);
        built.sort_unstable();
        expected.sort_unstable();
        assert_eq!(built, expected);
    }
}
