//! Finder menu items, Services, downloads and sharing.
//!
//! [`tool::Spec`] describes one operation on files. A Finder item and its service share the spec,
//! so each operation exists once.

pub mod ai_rename;
mod airdrop;
mod app_store;
mod clip;
mod compare;
mod create;
mod destinations;
mod disks;
mod downloads;
mod extensions;
mod files;
mod finder_ui;
mod folders;
mod git;
mod info;
mod jobs;
mod jxl;
mod kinds;
mod meta;
mod open;
mod settling;
mod share_menu;
mod tickets;
mod tool;
mod video;

use anyhow::{Result, bail};
use nitfix_core::{Feature, FeatureId, Output};
use tool::{Spec, Task, made};

const TOGGLE_HIDDEN: Spec = Spec::new(|_| {
    finder_ui::toggle_hidden()?;
    Ok(Output::default())
})
.menu(|look| vec![look.entry("eye")])
.without_files();
const INVERT: Spec = Spec::new(invert).menu(|look| vec![look.entry("circle.lefthalf.filled")]);

fn invert(task: &Task) -> Result<Output> {
    let place = task.place()?;
    if !task.paths.iter().all(|path| path.parent() == Some(&place)) {
        bail!("The selected items are in different folders");
    }
    finder_ui::invert(&place, &task.paths).map(made)
}

pub fn features() -> Vec<Box<dyn Feature>> {
    use FeatureId::*;
    let specs = [
        (FinderMenuNewTextFile, create::TEXT_FILE),
        (FinderMenuNewFromTemplate, create::TEMPLATE),
        (FinderMenuOpenInNewWindow, open::NEW_WINDOW),
        (FinderMenuDimensions, info::DIMENSIONS),
        (FinderMenuFileSize, info::SIZE),
        (FinderMenuDateCreated, info::CREATED),
        (FinderMenuDateModified, info::MODIFIED),
        (FinderMenuDateAdded, info::ADDED),
        (FinderMenuCopyPath, clip::PATH),
        (FinderMenuCopyFilename, clip::FILENAME),
        (FinderMenuCopyFileUrl, clip::FILE_URL),
        (FinderMenuCopyMarkdownLink, clip::MARKDOWN),
        (FinderMenuCopyContents, clip::CONTENTS),
        (FinderMenuOpenFolderWith, open::FOLDER_WITH),
        (FinderMenuMakeSymlink, create::SYMLINK),
        (FinderMenuCut, clip::CUT),
        (FinderMenuPaste, clip::PASTE),
        (FinderMenuPasteHere, clip::PASTE_HERE),
        (FinderMenuMoveToChosen, destinations::MOVE_CHOSEN),
        (FinderMenuMoveTo, destinations::MOVE_SAVED),
        (FinderMenuMoveToInline, destinations::MOVE_INLINE),
        (FinderMenuCopyToChosen, destinations::COPY_CHOSEN),
        (FinderMenuCopyTo, destinations::COPY_SAVED),
        (FinderMenuCopyToInline, destinations::COPY_INLINE),
        (FinderMenuCopyHere, destinations::COPY_HERE),
        (FinderMenuMoveHere, destinations::MOVE_HERE),
        (FinderMenuShare, open::SHARE),
        (FinderMenuInlineShare, open::INLINE_SHARE),
        (FinderMenuOpenInApp, open::IN_APP),
        (FinderMenuOpenInTerminal, open::TERMINAL),
        (FinderMenuAirdrop, open::AIRDROP),
        (FinderMenuEmail, open::EMAIL),
        (FinderMenuRunShortcut, open::SHORTCUT),
        (FinderMenuUpdateModifiedDate, meta::TOUCH),
        (FinderMenuFolderColor, meta::COLOR),
        (FinderMenuToggleHiddenFiles, TOGGLE_HIDDEN),
        (FinderMenuNewFolderInside, create::FOLDER_INSIDE),
        (FinderMenuFlattenFolder, folders::FLATTEN),
        (FinderMenuMakeExecutable, meta::EXECUTABLE),
        (FinderMenuInvertSelection, INVERT),
        (FinderMenuDeleteImmediately, folders::DELETE),
        (FinderMenuCopyChecksum, clip::CHECKSUM),
        (FinderMenuUnquarantine, meta::UNQUARANTINE),
        (FinderMenuScanQrCode, meta::QR),
        (FinderMenuRenameWithAi, ai_rename::RENAME),
        (FinderMenuRestoreOriginalName, ai_rename::RESTORE),
        (FinderMenuPrint, meta::PRINT),
        (FinderMenuRemoveLocation, meta::REMOVE_LOCATION),
        (FinderMenuRemoveMetadata, meta::REMOVE_METADATA),
        (FinderMenuLock, meta::LOCK),
        (FinderMenuUnlock, meta::UNLOCK),
        (FinderMenuGitRoot, git::ROOT),
        (FinderMenuGitGithub, git::GITHUB),
        (FinderMenuAppBundleId, info::BUNDLE_ID),
        (FinderMenuAppVersion, info::VERSION),
        (FinderMenuAppStoreShow, app_store::SHOW),
        (FinderMenuAppStoreUrl, app_store::COPY_URL),
        (FinderMenuIsIdentical, compare::IDENTICAL),
        (FinderMenuIsIdenticalInteractive, compare::WINDOW),
        (FinderMenuCopyFolderTree, folders::TREE),
        (FinderMenuCombineFolders, folders::COMBINE),
        (FinderMenuShowSymlinkOriginal, create::SYMLINK_ORIGINAL),
        (ServiceCopyPath, clip::PATH),
        (ServiceCopyFilename, clip::FILENAME),
        (ServiceCopyFileUrl, clip::FILE_URL),
        (ServiceCopyMarkdownLink, clip::MARKDOWN),
        (ServiceCopyFileContents, clip::CONTENTS),
        (ServiceCopyChecksum, clip::CHECKSUM_SERVICE),
        (ServiceAirdrop, open::AIRDROP),
        (ServiceRunShortcut, open::SHORTCUT_SERVICE),
        (ServiceScanQrCode, meta::QR),
        (ServiceRenameWithAi, ai_rename::RENAME),
        (ServiceRestoreOriginalName, ai_rename::RESTORE),
        (ServiceEmail, open::EMAIL),
        (ServiceOpenUrls, open::OPEN_URLS),
        (ServiceCopyUrls, open::COPY_URLS),
        (ServiceMoveTo, destinations::MOVE_CHOSEN),
        (ServiceCopyTo, destinations::COPY_CHOSEN),
        (ServiceOpenInTerminal, open::TERMINAL),
        (ServiceUpdateModifiedDate, meta::TOUCH),
        (ServiceMakeSymlink, create::SYMLINK),
        (ServiceUnquarantine, meta::UNQUARANTINE),
        (ServiceNewFolderInside, create::FOLDER_INSIDE),
        (ServiceFlattenFolder, folders::FLATTEN),
        (ServiceMakeExecutable, meta::EXECUTABLE),
        (ServiceNewTextFile, create::TEXT_FILE),
        (ServiceInvertSelection, INVERT),
        (ServiceToggleHiddenFiles, TOGGLE_HIDDEN),
        (ServiceLock, meta::LOCK),
        (ServiceUnlock, meta::UNLOCK),
        (ServiceAreIdentical, compare::IDENTICAL),
        (ServiceAreIdenticalInteractive, compare::WINDOW),
        (ServiceCopyFolderTree, folders::TREE),
        (ServiceCombineFolders, folders::COMBINE),
        (ServiceShowSymlinkOriginal, create::SYMLINK_ORIGINAL),
        (EjectAllDisks, disks::EJECT),
        (EmptyTrash, disks::EMPTY_TRASH),
    ];
    let mut features: Vec<Box<dyn Feature>> = specs.into_iter().map(|(id, spec)| spec.feature(id)).collect();
    features.extend([
        Box::new(airdrop::AutoTarget::default()) as Box<dyn Feature>,
        Box::new(airdrop::MoveReceived::default()),
        Box::new(airdrop::NoFinderWindow::default()),
        Box::new(share_menu::ShareMenu),
        Box::new(downloads::Archive),
        Box::new(downloads::Calendar::default()),
        Box::new(downloads::Lowercase::default()),
    ]);
    features
}

#[cfg(test)]
mod tests {
    use super::features;
    use nitfix_core::{CATALOG, Group};

    #[test]
    fn every_row_of_these_groups_has_one_feature() {
        let owned = [Group::FinderMenu, Group::Services, Group::Files, Group::Sharing];
        let mut wanted: Vec<_> =
            CATALOG.iter().filter(|entry| owned.contains(&entry.group)).map(|entry| entry.slug).collect();
        let mut built: Vec<_> = features().iter().map(|feature| feature.id().slug()).collect();
        wanted.sort();
        built.sort();
        assert_eq!(built, wanted);
    }
}
