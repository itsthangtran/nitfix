//! The engine thread: feature lifecycle, signals, timers and requests.

use crate::{
    host::EngineHost,
    router::{Change, Router, panic_text},
    system::Guard,
};
use anyhow::{Result, anyhow, bail};
use nitfix_core::{
    Feature, FeatureId, Group, Host, Invocation, Kind, Output, Permission, Signal,
    ipc::{FeatureState, MenuEntry, Request, Response},
    settings::Hotkey,
};
use nitfix_platform::{log, permissions};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    time::{Duration, Instant},
};

pub(crate) const MENU_BUDGET: Duration = Duration::from_millis(250);

pub(crate) type Reply = Box<dyn FnOnce(Response) + Send>;
pub(crate) type Snapshot = Arc<Vec<FeatureState>>;
pub(crate) type OnChange = Box<dyn Fn(Snapshot) + Send + Sync>;

pub(crate) enum Command {
    Request(Request, Reply),
    /// Sends the entries of one feature at a time, so a late reader still gets a partial menu.
    Menu {
        invocation: Invocation,
        deadline: Instant,
        sink: Sender<Vec<MenuEntry>>,
    },
    /// For every running feature.
    Signal(Signal),
    /// For one feature.
    Direct(FeatureId, Signal),
    Hotkey(FeatureId),
    FilterFailed(FeatureId, String),
    /// Carries the number of the tap that was lost.
    TapLost(u64),
    Shutdown(Sender<()>),
}

#[derive(Clone, Debug, PartialEq)]
enum Run {
    Off,
    Running,
    Waiting(Vec<Permission>),
    Failed(String),
}

struct Slot {
    id: FeatureId,
    feature: Box<dyn Feature>,
    run: Run,
    /// `enable` may have changed the Mac, in this session or in one that ended in a crash, and
    /// no `disable` has succeeded since.
    dirty: bool,
    hotkey_problem: Option<String>,
}

/// Menu items that a Shortcuts action is built on. Adding the action to a shortcut is the person's consent, so the
/// menu item need not be on.
const BEHIND_SHORTCUTS: [FeatureId; 3] =
    [FeatureId::ServiceToggleHiddenFiles, FeatureId::FinderMenuFolderColor, FeatureId::ServiceRenameWithAi];

pub(crate) struct Runtime {
    slots: Vec<Slot>,
    host: EngineHost,
    commands: Receiver<Command>,
    snapshot: Arc<Mutex<Snapshot>>,
    on_change: OnChange,
    poll: Duration,
    next_poll: Option<Instant>,
    tap: Option<Guard>,
    tap_count: u64,
    workspace: Option<Guard>,
    pasteboard: Option<Guard>,
    /// Hotkeys tried so far. `None` marks one macOS refused, so it is not tried on every turn.
    hotkeys: BTreeMap<FeatureId, (Hotkey, Option<Guard>)>,
}

pub(crate) fn log_error(id: FeatureId, response: &Response) {
    if let Response::Error { message } = response {
        log::error(format_args!("{}: {message}", id.slug()));
    }
}

/// Runs code from outside the engine without letting its panic end the engine.
fn guarded(what: &str, work: impl FnOnce()) {
    if let Err(panic) = catch_unwind(AssertUnwindSafe(work)) {
        log::error(format_args!("{what} panicked: {}", panic_text(&*panic)));
    }
}

fn permission_name(permission: Permission) -> &'static str {
    match permission {
        Permission::Accessibility => "Accessibility",
        Permission::ScreenRecording => "Screen Recording",
        Permission::FullDiskAccess => "Full Disk Access",
        Permission::Automation => "Automation",
        Permission::Microphone => "Microphone",
        Permission::Notifications => "Notifications",
    }
}

fn needs_text(missing: &[Permission]) -> String {
    let names: Vec<_> = missing.iter().map(|permission| permission_name(*permission)).collect();
    format!("Needs permission: {}", names.join(", "))
}

impl Runtime {
    pub fn new(
        mut features: Vec<Box<dyn Feature>>,
        host: EngineHost,
        commands: Receiver<Command>,
        on_change: OnChange,
        poll: Duration,
    ) -> Self {
        features.sort_by_key(|feature| feature.id());
        features.dedup_by_key(|feature| feature.id());
        let slots = features
            .into_iter()
            .map(|feature| Slot { id: feature.id(), feature, run: Run::Off, dirty: false, hotkey_problem: None })
            .collect();
        let mut runtime = Self {
            slots,
            host,
            commands,
            snapshot: Arc::default(),
            on_change,
            poll,
            next_poll: None,
            tap: None,
            tap_count: 0,
            workspace: None,
            pasteboard: None,
            hotkeys: BTreeMap::new(),
        };
        let states = runtime.states();
        if let Ok(mut snapshot) = runtime.snapshot.lock() {
            *snapshot = Arc::new(states);
        }
        runtime
    }

    pub fn snapshot(&self) -> Arc<Mutex<Snapshot>> {
        self.snapshot.clone()
    }

    pub fn serve(mut self) {
        for index in 0..self.slots.len() {
            if self.is_enabled(index) {
                self.slots[index].dirty = true;
                self.start(index);
            }
        }
        self.host.state.borrow_mut().changed = true;
        loop {
            self.reconcile();
            let next = [self.next_poll, self.host.next_timer()].into_iter().flatten().min();
            let command = match next {
                None => self.commands.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(at) => self.commands.recv_timeout(at.saturating_duration_since(Instant::now())),
            };
            match command {
                Ok(Command::Shutdown(done)) => {
                    self.finish();
                    let _ = done.send(());
                    return;
                }
                Ok(command) => self.handle(command),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            let now = Instant::now();
            while let Some((id, token)) = self.host.due_timer(now) {
                self.direct(id, &Signal::Timer { token });
            }
            if self.next_poll.is_some_and(|at| at <= now) {
                self.next_poll = None;
                self.retry_waiting();
            }
        }
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Request(request, reply) => {
                let response = self.answer(request);
                guarded("a reply handler", || reply(response));
            }
            Command::Menu { invocation, deadline, sink } => {
                self.menu(&invocation, deadline, |entries| sink.send(entries).is_ok());
            }
            Command::Signal(signal) => self.broadcast(&signal),
            Command::Direct(id, signal) => self.direct(id, &signal),
            Command::Hotkey(id) => {
                if let Err(error) = self.run(id, &Invocation::default()) {
                    self.report(id, &error);
                }
            }
            Command::FilterFailed(id, message) => {
                if let Ok(index) = self.find(id) {
                    self.crash(index, &message);
                }
            }
            Command::TapLost(number) if number == self.tap_count => self.lose_tap(),
            Command::TapLost(_) | Command::Shutdown(_) => {}
        }
    }

    fn answer(&mut self, request: Request) -> Response {
        let done = |result: Result<()>| result.map(|()| Response::Ok);
        let result = match request {
            Request::Ping => Ok(Response::Pong { version: env!("CARGO_PKG_VERSION").into(), pid: std::process::id() }),
            Request::List => Ok(Response::Features { features: self.states() }),
            Request::Enable { id, on } => done(self.enable(id, on)),
            Request::SetOptions { id, options } => done(self.set_options(id, options)),
            Request::SetHotkey { id, hotkey } => done(self.set_hotkey(id, hotkey)),
            Request::Run { id, invocation } => self.run(id, &invocation).map(|output| Response::Output { output }),
            Request::FinderMenu { invocation } => {
                let mut entries = Vec::new();
                self.menu(&invocation, Instant::now() + MENU_BUDGET, |mut more| {
                    entries.append(&mut more);
                    true
                });
                Ok(Response::Menu { entries })
            }
            Request::FinderPick { id, arg, invocation } => {
                // Finder shows nothing for a failed menu item, so this app has to.
                self.pick(id, Invocation { args: arg, ..invocation })
                    .inspect_err(|error| self.report(id, error))
                    .map(|output| Response::Output { output })
            }
            Request::Permissions => {
                let (granted, missing) =
                    permissions::ALL.iter().partition(|permission| self.host.system.granted(**permission));
                Ok(Response::Permissions { granted, missing })
            }
        };
        result.unwrap_or_else(|error| Response::Error { message: format!("{error:#}") })
    }

    /// For runs whose caller cannot show the error itself.
    fn report(&self, id: FeatureId, error: &anyhow::Error) {
        log::error(format_args!("{}: {error:#}", id.slug()));
        self.host.system.show_failure(&format!("{} did not work", id.descriptor().title), error);
    }

    fn find(&self, id: FeatureId) -> Result<usize> {
        self.slots
            .binary_search_by_key(&id, |slot| slot.id)
            .map_err(|_| anyhow!("{} is not part of this version", id.descriptor().title))
    }

    fn is_enabled(&self, index: usize) -> bool {
        self.host.state.borrow().store.entry(self.slots[index].id).is_some_and(|entry| entry.enabled)
    }

    /// Calls into a feature. The error is the panic message.
    fn call<R>(&mut self, index: usize, work: impl FnOnce(&mut dyn Feature, &dyn Host) -> R) -> Result<R, String> {
        let feature = &mut *self.slots[index].feature;
        catch_unwind(AssertUnwindSafe(|| work(feature, &self.host))).map_err(|panic| panic_text(&*panic))
    }

    fn set_run(&mut self, index: usize, run: Run) {
        if self.slots[index].run != run {
            self.slots[index].run = run;
            self.host.state.borrow_mut().changed = true;
        }
    }

    fn missing(&self, id: FeatureId) -> Vec<Permission> {
        id.descriptor().needs.iter().copied().filter(|need| !self.host.system.granted(*need)).collect()
    }

    /// Enables a feature, or enables it again after a change. Its filters, watches and timers
    /// are dropped first, so `enable` always sets up everything it needs.
    fn start(&mut self, index: usize) {
        let id = self.slots[index].id;
        let missing = self.missing(id);
        if !missing.is_empty() {
            // Once: a feature that already waits had its chance, and quitting tries again.
            if self.slots[index].dirty && !matches!(self.slots[index].run, Run::Waiting(_)) {
                self.log_restore(index);
            }
            self.set_run(index, Run::Waiting(missing));
            return;
        }
        self.host.release(id);
        self.slots[index].dirty = true;
        let problem = match self.call(index, |feature, host| feature.enable(host)) {
            Ok(Ok(())) => self.host.take_failure(id),
            Ok(Err(error)) => Some(format!("{error:#}")),
            Err(panic) => return self.crash(index, &panic),
        };
        match problem {
            None => self.set_run(index, Run::Running),
            Some(problem) => {
                log::error(format_args!("{}: {problem}", id.slug()));
                self.log_restore(index);
                self.set_run(index, Run::Failed(problem));
            }
        }
    }

    /// Undoes `enable` and drops what the feature holds.
    fn restore(&mut self, index: usize) -> Result<()> {
        let id = self.slots[index].id;
        self.host.release(id);
        let result = self.call(index, |feature, host| feature.disable(host));
        self.host.release(id);
        match result {
            Ok(result) => {
                self.slots[index].dirty = result.is_err();
                result
            }
            Err(panic) => Err(anyhow!("Turning it off failed: {panic}")),
        }
    }

    fn log_restore(&mut self, index: usize) {
        if let Err(error) = self.restore(index) {
            log::error(format_args!("{}: {error:#}", self.slots[index].id.slug()));
        }
    }

    /// Stops one feature after a panic and leaves the rest running.
    fn crash(&mut self, index: usize, message: &str) {
        log::error(format_args!("{} panicked: {message}", self.slots[index].id.slug()));
        self.log_restore(index);
        self.set_run(index, Run::Failed("Stopped after an internal error. Turn it off and on to try again.".into()));
    }

    fn enable(&mut self, id: FeatureId, on: bool) -> Result<()> {
        let index = self.find(id)?;
        let was_on = self.is_enabled(index) || self.slots[index].run != Run::Off;
        self.save(id, |entry| entry.enabled = on)?;
        if on {
            if self.slots[index].run != Run::Running {
                self.start(index);
            }
            return Ok(());
        }
        self.set_run(index, Run::Off);
        // Also when it is not running: an earlier session may have ended without restoring.
        if was_on { self.restore(index) } else { Ok(()) }
    }

    /// Answers `args.state` for a behavior with the state of its switch.
    fn switch(&mut self, index: usize, state: &Value) -> Result<Output> {
        let id = self.slots[index].id;
        let on = match state.as_str() {
            Some("get") => self.is_enabled(index),
            Some(wanted @ ("on" | "off" | "toggle")) => {
                let on = if wanted == "toggle" { !self.is_enabled(index) } else { wanted == "on" };
                self.enable(id, on)?;
                match &self.slots[index].run {
                    Run::Waiting(missing) => {
                        bail!("{} is on but not working yet. {}", id.descriptor().title, needs_text(missing))
                    }
                    Run::Failed(problem) => bail!("{} is on but not working. {problem}", id.descriptor().title),
                    Run::Off | Run::Running => on,
                }
            }
            _ => bail!("state must be get, on, off or toggle"),
        };
        Ok(Output { text: Some(if on { "on" } else { "off" }.into()), ..Output::default() })
    }

    fn set_options(&mut self, id: FeatureId, options: Value) -> Result<()> {
        let index = self.find(id)?;
        if !options.is_object() && !options.is_null() {
            bail!("Options must be an object");
        }
        self.save(id, |entry| entry.options = options)?;
        if self.is_enabled(index) {
            self.start(index);
        }
        Ok(())
    }

    fn save(&mut self, id: FeatureId, change: impl FnOnce(&mut nitfix_core::settings::Entry)) -> Result<()> {
        let mut state = self.host.state.borrow_mut();
        state.changed = true;
        state.store.update(id, change)
    }

    fn hotkey(&self, index: usize) -> Option<Hotkey> {
        self.host.state.borrow().store.entry(self.slots[index].id)?.hotkey
    }

    /// Actions always answer their hotkey; everything else only while it runs.
    fn wants_hotkey(&self, index: usize) -> bool {
        self.slots[index].id.descriptor().kind == Kind::Action || self.slots[index].run == Run::Running
    }

    /// Saves a hotkey only once macOS accepted it.
    fn set_hotkey(&mut self, id: FeatureId, hotkey: Option<Hotkey>) -> Result<()> {
        let index = self.find(id)?;
        let result = self.try_hotkey(index, hotkey);
        self.slots[index].hotkey_problem = result.as_ref().err().map(|error| format!("{error:#}"));
        self.host.state.borrow_mut().changed = true;
        result
    }

    fn try_hotkey(&mut self, index: usize, hotkey: Option<Hotkey>) -> Result<()> {
        let id = self.slots[index].id;
        let Some(new) = hotkey else {
            self.save(id, |entry| entry.hotkey = None)?;
            self.hotkeys.remove(&id);
            return Ok(());
        };
        let taken = (0..self.slots.len()).find(|other| *other != index && self.hotkey(*other) == hotkey);
        if let Some(other) = taken {
            bail!("This shortcut is already used by {}", self.slots[other].id.descriptor().title);
        }
        if matches!(self.hotkeys.get(&id), Some((current, Some(_))) if *current == new) {
            return Ok(());
        }
        let guard = self.wants_hotkey(index).then(|| self.register(id, new)).transpose()?;
        self.save(id, |entry| entry.hotkey = hotkey)?;
        match guard {
            Some(guard) => self.hotkeys.insert(id, (new, Some(guard))),
            None => self.hotkeys.remove(&id),
        };
        Ok(())
    }

    fn register(&self, id: FeatureId, hotkey: Hotkey) -> Result<Guard> {
        let commands = self.host.commands.clone();
        self.host.system.hotkey(
            hotkey,
            Box::new(move || {
                let _ = commands.send(Command::Hotkey(id));
            }),
        )
    }

    fn run(&mut self, id: FeatureId, invocation: &Invocation) -> Result<Output> {
        let index = self.find(id)?;
        let descriptor = id.descriptor();
        if descriptor.kind == Kind::Behavior
            && let Some(state) = invocation.args.get("state")
        {
            return self.switch(index, state);
        }
        if descriptor.kind == Kind::Behavior && self.slots[index].run != Run::Running {
            bail!("Turn on {} first", descriptor.title);
        }
        if matches!(descriptor.kind, Kind::Service | Kind::FinderItem)
            && !self.is_enabled(index)
            && !BEHIND_SHORTCUTS.contains(&id)
        {
            bail!("Turn on {} first", descriptor.title);
        }
        // macOS asks for these two itself the first time they are used.
        let mut missing = self.missing(id);
        missing.retain(|need| !matches!(need, Permission::Automation | Permission::Notifications));
        if !missing.is_empty() {
            bail!(needs_text(&missing));
        }
        match self.call(index, |feature, host| feature.run(invocation, host)) {
            Ok(result) => {
                if !self.is_enabled(index) {
                    self.set_run(index, Run::Off);
                }
                result
            }
            Err(panic) => {
                self.crash(index, &panic);
                bail!("{} stopped after an internal error", descriptor.title)
            }
        }
    }

    fn pick(&mut self, id: FeatureId, invocation: Invocation) -> Result<Output> {
        let index = self.find(id)?;
        if id.descriptor().kind != Kind::FinderItem || self.slots[index].run != Run::Running {
            bail!("{} is not available in the Finder menu", id.descriptor().title);
        }
        self.run(id, &invocation)
    }

    /// Collects entries in catalog order until the time is up or `emit` returns false.
    fn menu(&mut self, invocation: &Invocation, deadline: Instant, mut emit: impl FnMut(Vec<MenuEntry>) -> bool) {
        for index in 0..self.slots.len() {
            if self.slots[index].id.descriptor().kind != Kind::FinderItem || self.slots[index].run != Run::Running {
                continue;
            }
            if Instant::now() >= deadline {
                return;
            }
            match self.call(index, |feature, host| feature.finder_entries(invocation, host)) {
                Ok(entries) if entries.is_empty() => {}
                Ok(entries) => {
                    if !emit(entries) {
                        return;
                    }
                }
                Err(panic) => self.crash(index, &panic),
            }
        }
    }

    fn broadcast(&mut self, signal: &Signal) {
        if let Signal::AppActivated { bundle, .. } = signal {
            self.host.change_filters(Change::Front(Some(bundle.clone())));
        }
        for index in 0..self.slots.len() {
            if self.slots[index].run == Run::Running {
                self.signal(index, signal);
            }
        }
    }

    /// Actions get their own timers and messages even while they are not enabled.
    fn direct(&mut self, id: FeatureId, signal: &Signal) {
        let Ok(index) = self.find(id) else { return };
        if self.slots[index].run == Run::Running || id.descriptor().kind != Kind::Behavior {
            self.signal(index, signal);
        }
    }

    fn signal(&mut self, index: usize, signal: &Signal) {
        match self.call(index, |feature, host| feature.on_signal(signal, host)) {
            Ok(Ok(())) => {}
            Ok(Err(error)) => log::error(format_args!("{}: {error:#}", self.slots[index].id.slug())),
            Err(panic) => self.crash(index, &panic),
        }
    }

    fn retry_waiting(&mut self) {
        for index in 0..self.slots.len() {
            let Run::Waiting(before) = &self.slots[index].run else { continue };
            let before = before.clone();
            if before.iter().all(|need| self.host.system.granted(*need)) {
                self.start(index);
            }
        }
    }

    /// Starts and stops event sources to match what features need right now.
    fn reconcile(&mut self) {
        self.sync_tap();
        let running =
            |slot: &Slot, kinds: &[Kind]| slot.run == Run::Running && kinds.contains(&slot.id.descriptor().kind);
        let workspace =
            self.tap.is_some() || self.slots.iter().any(|slot| running(slot, &[Kind::Behavior, Kind::Action]));
        if workspace != self.workspace.is_some() {
            self.workspace = workspace.then(|| self.host.system.workspace(Box::new(self.signal_sink())));
            if self.tap.is_some() {
                self.host.change_filters(Change::Front(self.host.system.frontmost()));
            }
        }
        let pasteboard = self
            .slots
            .iter()
            .any(|slot| running(slot, &[Kind::Behavior]) && slot.id.descriptor().group == Group::Clipboard);
        if pasteboard != self.pasteboard.is_some() {
            self.pasteboard = None;
            if pasteboard {
                match self.host.system.pasteboard(Box::new(self.signal_sink())) {
                    Ok(guard) => self.pasteboard = Some(guard),
                    Err(error) => log::error(format_args!("clipboard polling did not start: {error:#}")),
                }
            }
        }
        self.sync_hotkeys();
        if self.slots.iter().any(|slot| matches!(slot.run, Run::Waiting(_))) {
            self.next_poll.get_or_insert_with(|| Instant::now() + self.poll);
        } else {
            self.next_poll = None;
        }
        self.publish();
    }

    fn signal_sink(&self) -> impl Fn(Signal) + Send + Sync + 'static {
        let commands = self.host.commands.clone();
        move |signal| {
            let _ = commands.send(Command::Signal(signal));
        }
    }

    fn sync_tap(&mut self) {
        let wanted = !self.host.state.borrow().filters.is_empty();
        if wanted == self.tap.is_some() {
            return;
        }
        if !wanted {
            self.host.state.borrow_mut().router = None;
            self.tap = None;
            return;
        }
        self.tap_count += 1;
        let (changes, router_changes) = mpsc::channel();
        let commands = self.host.commands.clone();
        let mut router = Router::new(router_changes, move |id, message| {
            let _ = commands.send(Command::FilterFailed(id, message));
        });
        let (commands, number) = (self.host.commands.clone(), self.tap_count);
        let tap = self.host.system.tap(
            Box::new(move |input| router.route(input)),
            Box::new(move || {
                let _ = commands.send(Command::TapLost(number));
            }),
        );
        match tap {
            Ok(tap) => {
                self.tap = Some(tap);
                let front = self.host.system.frontmost();
                let waiting = {
                    let mut state = self.host.state.borrow_mut();
                    state.router = Some(changes);
                    std::mem::take(&mut state.waiting)
                };
                self.host.change_filters(Change::Front(front));
                waiting.into_iter().for_each(|change| self.host.change_filters(change));
            }
            Err(error) => {
                log::error(format_args!("input tap did not start: {error:#}"));
                self.lose_tap();
            }
        }
    }

    /// Makes every feature that filters input wait for Accessibility.
    fn lose_tap(&mut self) {
        self.host.state.borrow_mut().router = None;
        self.tap = None;
        let filters = std::mem::take(&mut self.host.state.borrow_mut().filters);
        for id in filters.into_keys() {
            let Ok(index) = self.find(id) else { continue };
            self.log_restore(index);
            let missing = vec![Permission::Accessibility];
            let run = if self.is_enabled(index) { Run::Waiting(missing) } else { Run::Failed(needs_text(&missing)) };
            self.set_run(index, run);
        }
        self.host.state.borrow_mut().waiting.clear();
    }

    fn sync_hotkeys(&mut self) {
        for index in 0..self.slots.len() {
            let id = self.slots[index].id;
            let wanted = self.hotkey(index).filter(|_| self.wants_hotkey(index));
            if self.hotkeys.get(&id).map(|(hotkey, _)| *hotkey) == wanted {
                continue;
            }
            self.hotkeys.remove(&id);
            let Some(hotkey) = wanted else { continue };
            let result = self.register(id, hotkey);
            self.slots[index].hotkey_problem = result.as_ref().err().map(|error| format!("{error:#}"));
            self.hotkeys.insert(id, (hotkey, result.ok()));
            self.host.state.borrow_mut().changed = true;
        }
    }

    fn publish(&mut self) {
        if !std::mem::take(&mut self.host.state.borrow_mut().changed) {
            return;
        }
        let states = Arc::new(self.states());
        if let Ok(mut snapshot) = self.snapshot.lock() {
            *snapshot = states.clone();
        }
        guarded("the change handler", || (self.on_change)(states));
    }

    fn states(&mut self) -> Vec<FeatureState> {
        (0..self.slots.len())
            .map(|index| {
                let specs = self.call(index, |feature, _| feature.option_specs()).unwrap_or_default();
                let slot = &self.slots[index];
                let entry = self.host.state.borrow().store.entry(slot.id).cloned().unwrap_or_default();
                let problem = match &slot.run {
                    Run::Off | Run::Running => slot.hotkey_problem.clone(),
                    Run::Waiting(missing) => Some(needs_text(missing)),
                    Run::Failed(problem) => Some(problem.clone()),
                };
                FeatureState {
                    id: slot.id,
                    enabled: entry.enabled,
                    hotkey: entry.hotkey,
                    options: entry.options,
                    specs,
                    problem,
                }
            })
            .collect()
    }

    /// Puts the Mac back as it was. Saved settings stay, so the next launch starts the same.
    fn finish(mut self) {
        self.host.state.borrow_mut().router = None;
        self.tap = None;
        self.hotkeys.clear();
        self.workspace = None;
        self.pasteboard = None;
        for index in (0..self.slots.len()).rev() {
            if self.slots[index].dirty {
                self.log_restore(index);
            }
        }
        self.host.system.finish();
        while let Ok(command) = self.commands.try_recv() {
            if let Command::Request(_, reply) = command {
                guarded("a reply handler", || reply(Response::Error { message: "Nitfix is quitting".into() }));
            }
        }
    }
}
