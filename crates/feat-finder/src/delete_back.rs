//! Delete goes back and Shift+Delete forward. Finder shows nothing selected after going back,
//! so the folder just left gets selected.

use crate::{
    behavior::{KeyFilter, On, Part, Rule, give_back},
    ctx::{COMMAND, Ctx, Lane, poll},
    remap::{DELETE, PLAIN, SHIFT},
    view::{self, Focus},
};
use anyhow::Result;
use nitfix_core::{FeatureId, FilterSlot, Host, Signal};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

const PLACES: &[Focus] = &[Focus::Files];

#[derive(Default)]
pub struct DeleteBack {
    lane: Option<Lane>,
}

fn go(ctx: &Ctx, bracket: char) -> Result<()> {
    if ctx.has_key(bracket) {
        ctx.press(bracket, COMMAND);
        return Ok(());
    }
    // Many European layouts have no bracket key.
    view::press_menu(&bracket.to_string())
}

fn back(ctx: &Ctx) -> Result<()> {
    let left = view::window_title();
    go(ctx, '[')?;
    let Some(left) = left else { return Ok(()) };
    let arrived = poll(Duration::from_secs(2), || view::window_title().filter(|title| *title != left));
    if arrived.is_none() {
        return Ok(());
    }
    // The files of a large folder appear after its title.
    poll(Duration::from_secs(1), || {
        view::select_named(&left, Instant::now() + Duration::from_millis(1500)).ok().filter(|done| *done)
    });
    Ok(())
}

impl Part for DeleteBack {
    fn id(&self) -> FeatureId {
        FeatureId::DeleteKeyBack
    }

    fn start(&mut self, ctx: &Arc<Ctx>, host: &dyn Host) -> Result<()> {
        ctx.claim_delete(self.id())?;
        self.lane = Some(Lane::new(self.id()));
        let rule = |mods, name| Rule { on: On::Key(DELETE), mods, name, places: PLACES };
        let rules = vec![rule(PLAIN, "back"), rule(SHIFT, "forward")];
        host.add_filter(self.id(), FilterSlot::Normal, Box::new(KeyFilter::new(ctx, rules, host.poster(self.id()))));
        Ok(())
    }

    fn stop(&mut self, ctx: &Arc<Ctx>, _host: &dyn Host) -> Result<()> {
        self.lane = None;
        ctx.free_delete(self.id());
        Ok(())
    }

    fn signal(&mut self, signal: &Signal, ctx: &Arc<Ctx>, _host: &dyn Host) -> Result<()> {
        let Signal::Custom { name, data } = signal else { return Ok(()) };
        if !ctx.live(PLACES) {
            return give_back(data);
        }
        if let Some(lane) = &self.lane {
            let (ctx, name) = (ctx.clone(), *name);
            lane.run(move || if name == "back" { back(&ctx) } else { go(&ctx, ']') });
        }
        Ok(())
    }
}
