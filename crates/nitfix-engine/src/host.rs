//! The `Host` that features see. Lives on the engine thread.

use crate::{
    router::Change,
    runtime::Command,
    store::Store,
    system::{Guard, System},
};
use nitfix_core::{FeatureId, FilterSlot, Host, InputFilter, Invocation, Signal, ipc::Request};
use nitfix_platform::log;
use serde_json::Value;
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    path::PathBuf,
    sync::mpsc::Sender,
    time::{Duration, Instant},
};

pub(crate) struct State {
    pub store: Store,
    /// Set while the tap runs.
    pub router: Option<Sender<Change>>,
    /// Filters added before the tap runs.
    pub waiting: Vec<Change>,
    /// Filters per feature.
    pub filters: BTreeMap<FeatureId, usize>,
    timers: BTreeMap<(Instant, u64), (FeatureId, u64)>,
    timer_count: u64,
    watches: HashMap<FeatureId, Vec<Guard>>,
    /// A `watch` that could not start, by feature.
    failures: BTreeMap<FeatureId, String>,
    pub changed: bool,
}

pub(crate) struct EngineHost {
    pub commands: Sender<Command>,
    pub system: Box<dyn System>,
    pub state: RefCell<State>,
}

impl EngineHost {
    pub fn new(commands: Sender<Command>, system: Box<dyn System>, store: Store) -> Self {
        let state = State {
            store,
            router: None,
            waiting: Vec::new(),
            filters: BTreeMap::new(),
            timers: BTreeMap::new(),
            timer_count: 0,
            watches: HashMap::new(),
            failures: BTreeMap::new(),
            changed: false,
        };
        Self { commands, system, state: RefCell::new(state) }
    }

    /// Drops everything the feature asked the host to keep.
    pub fn release(&self, id: FeatureId) {
        self.remove_filters(id);
        self.unwatch(id);
        let mut state = self.state.borrow_mut();
        state.timers.retain(|_, (owner, _)| *owner != id);
        state.failures.remove(&id);
    }

    pub fn take_failure(&self, id: FeatureId) -> Option<String> {
        self.state.borrow_mut().failures.remove(&id)
    }

    pub fn next_timer(&self) -> Option<Instant> {
        self.state.borrow().timers.keys().next().map(|(at, _)| *at)
    }

    /// Takes one timer that is due.
    pub fn due_timer(&self, now: Instant) -> Option<(FeatureId, u64)> {
        let mut state = self.state.borrow_mut();
        let entry = state.timers.first_entry().filter(|entry| entry.key().0 <= now)?;
        Some(entry.remove())
    }

    pub fn change_filters(&self, change: Change) {
        let mut state = self.state.borrow_mut();
        let unsent = match &state.router {
            // A send fails only when the tap is gone; losing the tap re-enables the feature.
            Some(router) => router.send(change).err().map(|error| error.0),
            None => Some(change),
        };
        let removed = match unsent {
            Some(Change::Remove(id)) => {
                let (gone, kept) = std::mem::take(&mut state.waiting)
                    .into_iter()
                    .partition(|change| matches!(change, Change::Add { id: other, .. } if *other == id));
                state.waiting = kept;
                gone
            }
            Some(change @ Change::Add { .. }) => {
                state.waiting.push(change);
                Vec::new()
            }
            Some(Change::Front(_)) | None => Vec::new(),
        };
        drop(state);
        // Dropping a filter runs feature code, so the state must not be borrowed.
        drop(removed);
    }
}

impl Host for EngineHost {
    fn add_filter(&self, id: FeatureId, slot: FilterSlot, filter: Box<dyn InputFilter>) {
        *self.state.borrow_mut().filters.entry(id).or_default() += 1;
        self.change_filters(Change::Add { id, slot, filter });
    }

    fn remove_filters(&self, id: FeatureId) {
        let had = self.state.borrow_mut().filters.remove(&id).is_some();
        if had {
            self.change_filters(Change::Remove(id));
        }
    }

    fn poster(&self, id: FeatureId) -> Box<dyn Fn(&'static str, Value) + Send + Sync> {
        let commands = self.commands.clone();
        Box::new(move |name, data| {
            // Fails only while the app quits.
            let _ = commands.send(Command::Direct(id, Signal::Custom { name, data }));
        })
    }

    /// A second timer with the same token replaces the first.
    fn wake_after(&self, id: FeatureId, delay: Duration, token: u64) {
        let mut state = self.state.borrow_mut();
        state.timers.retain(|_, timer| *timer != (id, token));
        state.timer_count += 1;
        let key = (Instant::now() + delay, state.timer_count);
        state.timers.insert(key, (id, token));
    }

    fn watch(&self, id: FeatureId, dir: PathBuf) {
        let commands = self.commands.clone();
        let watch = self.system.folder(
            &dir,
            Box::new(move |path| {
                let _ = commands.send(Command::Direct(id, Signal::PathChanged { path }));
            }),
        );
        let mut state = self.state.borrow_mut();
        match watch {
            Ok(watch) => state.watches.entry(id).or_default().push(watch),
            Err(error) => {
                log::error(format_args!("{}: {error:#}", id.slug()));
                state.failures.insert(id, error.to_string());
            }
        }
    }

    fn unwatch(&self, id: FeatureId) {
        let watches = self.state.borrow_mut().watches.remove(&id);
        drop(watches);
    }

    fn options(&self, id: FeatureId) -> Value {
        self.state.borrow().store.entry(id).map_or(Value::Null, |entry| entry.options.clone())
    }

    fn set_options(&self, id: FeatureId, value: Value) {
        let mut state = self.state.borrow_mut();
        match state.store.update(id, |entry| entry.options = value) {
            Ok(()) => state.changed = true,
            Err(error) => log::error(format_args!("{}: {error:#}", id.slug())),
        }
    }

    fn invoke(&self, id: FeatureId, invocation: Invocation) {
        let reply = Box::new(move |response| crate::runtime::log_error(id, &response));
        let _ = self.commands.send(Command::Request(Request::Run { id, invocation }, reply));
    }

    fn set_enabled(&self, id: FeatureId, on: bool) {
        let reply = Box::new(move |response| crate::runtime::log_error(id, &response));
        let _ = self.commands.send(Command::Request(Request::Enable { id, on }, reply));
    }
}
