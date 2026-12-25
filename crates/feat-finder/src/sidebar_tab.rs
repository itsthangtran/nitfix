//! A middle click on a sidebar place opens it in a new tab.

use crate::{
    behavior::Part,
    ctx::{COMMAND, Ctx, FINDER, Lane, lock, poll},
    remap::PLAIN,
    view,
};
use anyhow::{Context, Result};
use nitfix_core::{FeatureId, FilterSlot, Host, Input, InputFilter, Mods, MouseButton, Signal, Synth, Verdict};
use nitfix_platform::{ax::Element, defaults::Domain, synth};
use serde_json::json;
use std::{sync::Arc, time::Duration};

struct MiddleClick {
    ctx: Arc<Ctx>,
    post: crate::behavior::Poster,
}

impl InputFilter for MiddleClick {
    fn on_input(&mut self, input: &Input, front: Option<&str>) -> Verdict {
        lock(&self.ctx.cache).note(input);
        // Finder ignores the middle button, so there is nothing to hold back.
        if let Input::MouseUp { button: MouseButton::Middle, at, mods } = input
            && front == Some(FINDER)
            && *mods == PLAIN
        {
            (self.post)("middle", json!(at));
        }
        Verdict::Pass
    }
}

fn click(at: (f64, f64), mods: Mods) {
    synth::post(&[Synth::Click { button: MouseButton::Left, at, mods }]);
}

fn tab_count() -> usize {
    let tabs = || {
        let children = view::finder()?.focused_window().ok()?.elements("AXChildren").ok()?;
        let bar = children.into_iter().find(|child| child.string("AXRole").is_ok_and(|role| role == "AXTabGroup"))?;
        let is_tab = |tab: &Element| tab.string("AXSubrole").is_ok_and(|kind| kind == "AXTabButton");
        Some(bar.elements("AXChildren").ok()?.iter().filter(|tab| is_tab(tab)).count())
    };
    tabs().unwrap_or(1)
}

#[derive(Default)]
pub struct SidebarTab {
    lane: Option<Lane>,
}

impl Part for SidebarTab {
    fn id(&self) -> FeatureId {
        FeatureId::SidebarMiddleClickTab
    }

    fn start(&mut self, ctx: &Arc<Ctx>, host: &dyn Host) -> Result<()> {
        self.lane = Some(Lane::new(self.id()));
        host.add_filter(
            self.id(),
            FilterSlot::Normal,
            Box::new(MiddleClick { ctx: ctx.clone(), post: host.poster(self.id()) }),
        );
        Ok(())
    }

    fn stop(&mut self, _ctx: &Arc<Ctx>, _host: &dyn Host) -> Result<()> {
        self.lane = None;
        Ok(())
    }

    fn signal(&mut self, signal: &Signal, ctx: &Arc<Ctx>, _host: &dyn Host) -> Result<()> {
        let Signal::Custom { data, .. } = signal else { return Ok(()) };
        let at: (f64, f64) = serde_json::from_value(data.clone()).context("The click has no position")?;
        let Some(lane) = self.lane.as_ref().filter(|_| view::sidebar_item_at(at)) else { return Ok(()) };
        // With "Open folders in tabs" off, Command+click makes a window, so open the tab first.
        if Domain::app(FINDER).read("FinderSpawnTab")?.and_then(|tabs| tabs.as_bool()) != Some(false) {
            click(at, COMMAND);
            return Ok(());
        }
        let ctx = ctx.clone();
        lane.run(move || {
            let before = tab_count();
            ctx.press('t', COMMAND);
            poll(Duration::from_secs(2), || (tab_count() > before).then_some(()))
                .context("Finder did not open a new tab")?;
            if view::sidebar_item_at(at) {
                click(at, PLAIN);
            }
            Ok(())
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::behavior::tests::recorder;

    #[test]
    fn only_a_plain_middle_click_in_finder_counts() {
        let (post, seen) = recorder();
        let mut filter = MiddleClick { ctx: Arc::default(), post };
        let up = |button, mods| Input::MouseUp { button, at: (1.0, 2.0), mods };
        for (input, front) in [
            (up(MouseButton::Middle, PLAIN), Some("com.apple.Safari")),
            (up(MouseButton::Left, PLAIN), Some(FINDER)),
            (up(MouseButton::Middle, COMMAND), Some(FINDER)),
        ] {
            assert_eq!(filter.on_input(&input, front), Verdict::Pass);
        }
        assert!(lock(&seen).is_empty());
        assert_eq!(filter.on_input(&up(MouseButton::Middle, PLAIN), Some(FINDER)), Verdict::Pass);
        assert_eq!(*lock(&seen), ["middle"]);
    }
}
