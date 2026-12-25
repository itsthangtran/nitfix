//! Finder keyboard and window behavior.
//!
//! Input filters never ask Finder anything. They read the focus that [`ctx`] caches, hold a key
//! back when it may get a new meaning, and the engine thread checks Finder once more before it
//! acts. When the check fails, the key goes back to where it was headed.

mod actions;
mod behavior;
mod closed_tabs;
mod create;
mod ctx;
mod cut_paste;
mod delete_back;
mod dock_click;
mod naming;
mod new_file;
mod paste_file;
mod preference;
mod remap;
mod sidebar_tab;
mod spacers;
mod transfer;
mod view;
mod windows;

use actions::{Action, Kind};
use behavior::Behavior;
use ctx::Ctx;
use nitfix_core::Feature;
use preference::Preference;
use remap::Remap;
use std::sync::Arc;
use transfer::Mode;

pub fn features() -> Vec<Box<dyn Feature>> {
    let ctx = &Arc::new(Ctx::default());
    vec![
        Box::new(Behavior::new(cut_paste::CutPaste::default(), ctx)),
        Box::new(Behavior::new(Remap::OpenWithReturn, ctx)),
        Box::new(Behavior::new(closed_tabs::ClosedTabs::default(), ctx)),
        Box::new(Behavior::new(new_file::NewFile::default(), ctx)),
        Box::new(Behavior::new(Remap::DeleteToTrash, ctx)),
        Box::new(Behavior::new(delete_back::DeleteBack::default(), ctx)),
        Box::new(Behavior::new(paste_file::PasteFile::default(), ctx)),
        Box::new(Behavior::new(Remap::EscapeToParent, ctx)),
        Box::new(Behavior::new(sidebar_tab::SidebarTab::default(), ctx)),
        Box::new(Behavior::new(Preference::column_width(), ctx)),
        Box::new(Action::new(Kind::FitColumns, ctx)),
        Box::new(Action::new(Kind::InvertSelection, ctx)),
        Box::new(Action::new(Kind::Transfer(Mode::Move), ctx)),
        Box::new(Action::new(Kind::Transfer(Mode::Copy), ctx)),
        Box::new(Behavior::new(windows::WindowOnActivate::default(), ctx)),
        Box::new(Behavior::new(windows::CloseOnQuit::default(), ctx)),
        Box::new(Behavior::new(dock_click::DockClick::default(), ctx)),
        Box::new(Behavior::new(Preference::hidden_files(), ctx)),
        Box::new(windows::ToggleFinder::new(ctx)),
        Box::new(spacers::Spacers),
    ]
}

#[cfg(test)]
mod tests {
    use nitfix_core::{CATALOG, Group};

    #[test]
    fn every_finder_row_has_exactly_one_feature() {
        let mut built: Vec<_> = super::features().iter().map(|feature| feature.id()).collect();
        built.sort();
        let listed: Vec<_> = CATALOG.iter().filter(|row| row.group == Group::Finder).map(|row| row.id).collect();
        assert_eq!(built, listed);
    }
}
