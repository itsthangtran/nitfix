//! Remembers each tab closed with Command+W and opens the last one again.

use crate::{
    behavior::{KeyFilter, On, Part, Rule, give_back},
    ctx::{COMMAND, Ctx, Lane, lock, poll},
    view::{self, Focus},
};
use anyhow::Result;
use nitfix_core::{FeatureId, FilterSlot, Host, Mods, Signal};
use nitfix_platform::finder_events::{self as events, View};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

const LIMIT: usize = 50;
const CLOSE_PLACES: &[Focus] = &[Focus::Files, Focus::Sidebar];
const REOPEN_PLACES: &[Focus] = &[Focus::Files, Focus::Sidebar, Focus::Desktop];

#[derive(Clone, Debug, PartialEq)]
struct Closed {
    folder: PathBuf,
    view: View,
}

/// Newest last.
#[derive(Debug, Default)]
struct Stack(Vec<Closed>);

impl Stack {
    fn push(&mut self, tab: Closed) {
        if self.0.len() == LIMIT {
            self.0.remove(0);
        }
        self.0.push(tab);
    }

    /// Skips folders that were deleted since.
    fn pop(&mut self, exists: impl Fn(&Path) -> bool) -> Option<Closed> {
        while let Some(tab) = self.0.pop() {
            if exists(&tab.folder) {
                return Some(tab);
            }
        }
        None
    }
}

#[derive(Default)]
pub struct ClosedTabs {
    stack: Arc<Mutex<Stack>>,
    lane: Option<Lane>,
}

fn close(ctx: &Ctx, stack: &Mutex<Stack>) -> Result<()> {
    let front = events::front_window();
    // The tab must close even when Finder could not tell what it shows.
    ctx.press('w', COMMAND);
    if let Some(window) = front?
        && let Some(folder) = window.folder
    {
        lock(stack).push(Closed { folder, view: window.view });
        // Two quick closes must not read the same tab twice.
        poll(Duration::from_millis(600), || events::window_ids().ok().filter(|ids| !ids.contains(&window.id)));
    }
    Ok(())
}

fn reopen(ctx: &Ctx, stack: &Mutex<Stack>) -> Result<()> {
    let Some(tab) = lock(stack).pop(Path::is_dir) else { return Ok(()) };
    let before = events::window_ids()?;
    if before.is_empty() {
        events::new_window(Some(&tab.folder))?;
        if let Some(window) = events::front_window()? {
            events::set_view(window.id, tab.view)?;
        }
        return Ok(());
    }
    // A new tab opens behind the current one, so go to the last tab first.
    if view::show_last_tab() {
        std::thread::sleep(Duration::from_millis(150));
    }
    ctx.press('t', COMMAND);
    let new = poll(Duration::from_secs(3), || events::window_ids().ok()?.into_iter().find(|id| !before.contains(id)));
    let Some(id) = new else {
        lock(stack).push(tab);
        anyhow::bail!("Finder did not open a new tab");
    };
    events::show_folder(id, &tab.folder)?;
    Ok(events::set_view(id, tab.view)?)
}

impl Part for ClosedTabs {
    fn id(&self) -> FeatureId {
        FeatureId::ReopenClosedTab
    }

    fn start(&mut self, ctx: &Arc<Ctx>, host: &dyn Host) -> Result<()> {
        self.lane = Some(Lane::new(self.id()));
        let rules = vec![
            Rule { on: On::Letter('w'), mods: COMMAND, name: "close", places: CLOSE_PLACES },
            Rule { on: On::Letter('t'), mods: Mods { shift: true, ..COMMAND }, name: "reopen", places: REOPEN_PLACES },
        ];
        host.add_filter(self.id(), FilterSlot::Normal, Box::new(KeyFilter::new(ctx, rules, host.poster(self.id()))));
        Ok(())
    }

    fn stop(&mut self, _ctx: &Arc<Ctx>, _host: &dyn Host) -> Result<()> {
        self.lane = None;
        lock(&self.stack).0.clear();
        Ok(())
    }

    fn signal(&mut self, signal: &Signal, ctx: &Arc<Ctx>, _host: &dyn Host) -> Result<()> {
        let Signal::Custom { name, data } = signal else { return Ok(()) };
        let closing = *name == "close";
        if !ctx.live(if closing { CLOSE_PLACES } else { REOPEN_PLACES }) {
            return give_back(data);
        }
        if let Some(lane) = &self.lane {
            let (ctx, stack) = (ctx.clone(), self.stack.clone());
            lane.run(move || if closing { close(&ctx, &stack) } else { reopen(&ctx, &stack) });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(name: &str) -> Closed {
        Closed { folder: name.into(), view: View::LIST }
    }

    #[test]
    fn the_newest_existing_folder_comes_back_first() {
        let mut stack = Stack::default();
        ["/a", "/b", "/gone"].iter().for_each(|name| stack.push(tab(name)));
        let exists = |path: &Path| path != Path::new("/gone");
        assert_eq!(stack.pop(exists), Some(tab("/b")));
        assert_eq!(stack.pop(exists), Some(tab("/a")));
        assert_eq!(stack.pop(exists), None);
    }

    #[test]
    fn old_tabs_are_dropped_at_the_limit() {
        let mut stack = Stack::default();
        (0..=LIMIT).for_each(|index| stack.push(tab(&index.to_string())));
        assert_eq!(stack.0.len(), LIMIT);
        assert_eq!(stack.0[0], tab("1"));
    }
}
