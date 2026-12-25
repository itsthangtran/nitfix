//! Opening, closing and hiding Finder as a whole.

use crate::{
    behavior::{KeyFilter, Part, Wanted, give_back, same_mods, state_output, wanted},
    ctx::{COMMAND, Ctx, FINDER, Lane, lock},
    view::{self, Focus},
};
use anyhow::Result;
use nitfix_core::{Feature, FeatureId, FilterSlot, Host, Input, InputFilter, Invocation, Key, Output, Signal, Verdict};
use nitfix_platform::{apps, ax::Element, finder_events as events, windows};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

/// Brings an app forward. macOS may refuse a background app, but not through Accessibility.
fn bring_forward(pid: i32) -> Result<()> {
    let direct = Element::app(pid).set_flag("AXFrontmost", true);
    if apps::activate(pid).is_err() {
        direct?;
    }
    Ok(())
}

/// What happened around a Finder activation, to tell a person's switch from a side effect.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Traces {
    clicked: Option<Instant>,
    /// Another app quit or hid, or Finder itself just started.
    app_left: Option<Instant>,
}

const NEAR: Duration = Duration::from_millis(700);
/// The notice that another app quit can come after Finder got its turn.
const SETTLE: Duration = Duration::from_millis(250);

/// A click brings Finder forward on the desktop or in the Dock, which opens a window by itself.
fn meant(traces: Traces, activated: Instant) -> bool {
    let near = |event: Option<Instant>| event.is_some_and(|event| event + NEAR >= activated);
    !near(traces.clicked) && !near(traces.app_left)
}

struct ClickTrace(Arc<Mutex<Traces>>);

impl InputFilter for ClickTrace {
    fn on_input(&mut self, input: &Input, _front: Option<&str>) -> Verdict {
        if let Input::MouseDown { .. } | Input::MouseUp { .. } = input {
            lock(&self.0).clicked = Some(Instant::now());
        }
        Verdict::Pass
    }
}

#[derive(Default)]
pub struct WindowOnActivate {
    traces: Arc<Mutex<Traces>>,
    activated: Option<Instant>,
    lane: Option<Lane>,
}

impl Part for WindowOnActivate {
    fn id(&self) -> FeatureId {
        FeatureId::FinderNewWindowOnActivate
    }

    fn follows_focus(&self) -> bool {
        false
    }

    fn start(&mut self, _ctx: &Arc<Ctx>, host: &dyn Host) -> Result<()> {
        self.lane = Some(Lane::new(self.id()));
        host.add_filter(self.id(), FilterSlot::Normal, Box::new(ClickTrace(self.traces.clone())));
        Ok(())
    }

    fn stop(&mut self, _ctx: &Arc<Ctx>, _host: &dyn Host) -> Result<()> {
        self.lane = None;
        self.activated = None;
        Ok(())
    }

    fn signal(&mut self, signal: &Signal, ctx: &Arc<Ctx>, host: &dyn Host) -> Result<()> {
        match signal {
            Signal::AppTerminated { .. } | Signal::AppHidden { .. } => {
                lock(&self.traces).app_left = Some(Instant::now())
            }
            Signal::AppLaunched { bundle, .. } if bundle == FINDER => {
                lock(&self.traces).app_left = Some(Instant::now())
            }
            Signal::AppActivated { bundle, .. } if bundle == FINDER => {
                self.activated = Some(Instant::now());
                host.wake_after(self.id(), SETTLE, 0);
            }
            Signal::AppActivated { .. } => self.activated = None,
            Signal::Timer { .. } => {
                let meant = self.activated.take().is_some_and(|at| meant(*lock(&self.traces), at));
                if let Some(lane) = self.lane.as_ref().filter(|_| meant && !ctx.is_quiet()) {
                    let ctx = ctx.clone();
                    lane.run(move || ctx.ensure_window());
                }
            }
            _ => {}
        }
        Ok(())
    }
}

/// Command+Q in Finder closes its windows. In the app switcher the key belongs to whatever app is
/// picked there, so it passes and the engine looks whether that is Finder.
struct QuitFilter {
    keys: KeyFilter,
    switching: bool,
}

const TAB: Key = Key(48);
const ESCAPE: Key = Key(53);
const ANYWHERE: &[Focus] = &[Focus::Files, Focus::Desktop, Focus::Sidebar, Focus::Text, Focus::QuickLook, Focus::Other];

impl InputFilter for QuitFilter {
    fn on_input(&mut self, input: &Input, front: Option<&str>) -> Verdict {
        lock(&self.keys.ctx.cache).note(input);
        if let Some(verdict) = self.keys.follow_up(input) {
            return verdict;
        }
        match input {
            Input::ModsChanged { mods, .. } if !mods.command => self.switching = false,
            Input::KeyDown(event)
                if event.key == TAB && event.mods.command && !event.mods.control && !event.mods.option =>
            {
                self.switching = true;
            }
            Input::KeyDown(event) if event.key == ESCAPE => self.switching = false,
            Input::KeyDown(event) if event.key == self.keys.ctx.key('q') && same_mods(event.mods, COMMAND) => {
                if self.switching {
                    (self.keys.post)("switcher", serde_json::Value::Null);
                } else if front == Some(FINDER) && lock(&self.keys.ctx.cache).allows(ANYWHERE) {
                    return self.keys.take("quit", event);
                }
            }
            _ => {}
        }
        Verdict::Pass
    }
}

#[derive(Default)]
pub struct CloseOnQuit {
    /// The last active app other than Finder.
    previous: Option<i32>,
    /// The switcher still ends on Finder after its windows closed.
    leave_until: Option<Instant>,
    lane: Option<Lane>,
}

impl CloseOnQuit {
    fn previous_app(&self) -> Option<i32> {
        let running = apps::running();
        let usable =
            |pid: &i32| running.iter().any(|app| app.pid == *pid && app.regular && !app.hidden && app.bundle != FINDER);
        self.previous.filter(|pid| usable(pid)).or_else(|| {
            windows::on_screen().into_iter().filter(|window| window.layer == 0).map(|window| window.pid).find(usable)
        })
    }

    fn leave_finder(&self) -> Result<()> {
        self.previous_app().map_or(Ok(()), bring_forward)
    }
}

impl Part for CloseOnQuit {
    fn id(&self) -> FeatureId {
        FeatureId::CommandQClosesFinder
    }

    fn start(&mut self, ctx: &Arc<Ctx>, host: &dyn Host) -> Result<()> {
        self.lane = Some(Lane::new(self.id()));
        let keys = KeyFilter::new(ctx, Vec::new(), host.poster(self.id()));
        host.add_filter(self.id(), FilterSlot::Normal, Box::new(QuitFilter { keys, switching: false }));
        Ok(())
    }

    fn stop(&mut self, _ctx: &Arc<Ctx>, _host: &dyn Host) -> Result<()> {
        *self = Self::default();
        Ok(())
    }

    fn signal(&mut self, signal: &Signal, ctx: &Arc<Ctx>, host: &dyn Host) -> Result<()> {
        match signal {
            Signal::AppActivated { bundle, .. } if bundle == FINDER => {
                if self.leave_until.take().is_some_and(|until| Instant::now() < until) {
                    self.leave_finder()?;
                }
            }
            Signal::AppActivated { pid, .. } => self.previous = Some(*pid),
            Signal::Custom { name: "quit", data } => {
                if view::launcher_open() {
                    return give_back(data);
                }
                if let Some(lane) = &self.lane {
                    let done = host.poster(self.id());
                    lane.run(move || {
                        let closed = events::close_windows();
                        done("closed", serde_json::Value::Null);
                        Ok(closed?)
                    });
                }
            }
            Signal::Custom { name: "closed", .. } => self.leave_finder()?,
            Signal::Custom { name: "switcher", .. } if view::switcher_on_finder() => {
                ctx.keep_quiet(Duration::from_secs(5));
                self.leave_until = Some(Instant::now() + Duration::from_secs(5));
                if let Some(lane) = &self.lane {
                    lane.run(|| Ok(events::close_windows()?));
                }
            }
            _ => {}
        }
        Ok(())
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Turn {
    Show,
    Hide,
    Stay,
}

fn turn(wanted: Wanted, shown: bool) -> Turn {
    match wanted {
        Wanted::Get => Turn::Stay,
        Wanted::Set(on) if on == shown => Turn::Stay,
        Wanted::Set(true) => Turn::Show,
        Wanted::Set(false) => Turn::Hide,
        Wanted::Toggle if shown => Turn::Hide,
        Wanted::Toggle => Turn::Show,
    }
}

pub struct ToggleFinder {
    ctx: Arc<Ctx>,
    lane: Option<Lane>,
}

impl ToggleFinder {
    pub fn new(ctx: &Arc<Ctx>) -> Self {
        Self { ctx: ctx.clone(), lane: None }
    }
}

impl Feature for ToggleFinder {
    fn id(&self) -> FeatureId {
        FeatureId::ToggleFinder
    }

    fn run(&mut self, invocation: &Invocation, _host: &dyn Host) -> Result<Output> {
        let app = apps::find(FINDER).into_iter().next().ok_or_else(|| anyhow::anyhow!("Finder is not running"))?;
        // An active Finder without a window looks like any empty desktop, so it counts as away.
        let shown = apps::frontmost().is_some_and(|front| front.pid == app.pid) && view::has_visible_window();
        let turn = turn(wanted(invocation)?, shown);
        let on = match turn {
            Turn::Stay => shown,
            Turn::Hide => {
                apps::hide(app.pid)?;
                false
            }
            Turn::Show => {
                let (ctx, id) = (self.ctx.clone(), self.id());
                self.lane.get_or_insert_with(|| Lane::new(id)).run(move || {
                    if !view::reveal_window() {
                        ctx.ensure_window()?;
                    }
                    events::activate()?;
                    Ok(())
                });
                true
            }
        };
        Ok(state_output(on))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::behavior::tests::{down, recorder};
    use nitfix_core::Mods;

    #[test]
    fn only_a_switch_by_the_person_opens_a_window() {
        let start = Instant::now();
        let at = |millis| start + Duration::from_millis(millis);
        assert!(meant(Traces::default(), at(5000)));
        assert!(meant(Traces { clicked: Some(at(1000)), app_left: Some(at(1000)) }, at(5000)));
        assert!(!meant(Traces { clicked: Some(at(4900)), app_left: None }, at(5000)));
        // An app that quit is reported just after Finder took over.
        assert!(!meant(Traces { clicked: None, app_left: Some(at(5100)) }, at(5000)));
    }

    #[test]
    fn quit_is_taken_in_finder_but_never_in_the_switcher() {
        let ctx = Arc::new(Ctx::default());
        let (post, seen) = recorder();
        let mut filter = QuitFilter { keys: KeyFilter::new(&ctx, Vec::new(), post), switching: false };
        let quit = down(12, COMMAND, false);
        assert_eq!(filter.on_input(&quit, Some(FINDER)), Verdict::Pass);
        lock(&ctx.cache).focus = Focus::Text;
        assert_eq!(filter.on_input(&quit, Some("com.apple.TextEdit")), Verdict::Pass);
        assert!(lock(&seen).is_empty());
        assert_eq!(filter.on_input(&quit, Some(FINDER)), Verdict::Consume);
        // Another app may be picked in the switcher while Finder is active.
        filter.on_input(&down(48, COMMAND, false), Some(FINDER));
        assert_eq!(filter.on_input(&quit, Some(FINDER)), Verdict::Pass);
        filter.on_input(&Input::ModsChanged { key: Key(55), mods: Mods::default() }, Some(FINDER));
        assert_eq!(filter.on_input(&quit, Some(FINDER)), Verdict::Consume);
        assert_eq!(*lock(&seen), ["quit", "switcher", "quit"]);
    }

    #[test]
    fn toggle_and_fixed_states_agree() {
        assert_eq!(turn(Wanted::Toggle, true), Turn::Hide);
        assert_eq!(turn(Wanted::Toggle, false), Turn::Show);
        assert_eq!(turn(Wanted::Set(true), true), Turn::Stay);
        assert_eq!(turn(Wanted::Set(false), true), Turn::Hide);
        assert_eq!(turn(Wanted::Get, false), Turn::Stay);
    }
}
