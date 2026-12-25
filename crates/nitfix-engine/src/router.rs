//! Runs input filters on the tap thread. The engine changes it only by message.

use nitfix_core::{FeatureId, FilterSlot, Input, InputFilter, Verdict};
use std::{
    any::Any,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::mpsc::Receiver,
};

pub(crate) enum Change {
    Add {
        id: FeatureId,
        slot: FilterSlot,
        filter: Box<dyn InputFilter>,
    },
    Remove(FeatureId),
    /// Bundle id of the active app.
    Front(Option<String>),
}

type Filters = Vec<(FeatureId, Box<dyn InputFilter>)>;

pub(crate) struct Router {
    changes: Receiver<Change>,
    early: Filters,
    normal: Filters,
    front: Option<String>,
    on_failure: Box<dyn Fn(FeatureId, String) + Send>,
}

impl Router {
    pub fn new(changes: Receiver<Change>, on_failure: impl Fn(FeatureId, String) + Send + 'static) -> Self {
        Self { changes, early: Vec::new(), normal: Vec::new(), front: None, on_failure: Box::new(on_failure) }
    }

    /// The first filter that does not pass decides. Early filters go first, then catalog order.
    pub fn route(&mut self, input: &Input) -> Verdict {
        while let Ok(change) = self.changes.try_recv() {
            self.apply(change);
        }
        let mut failed = Vec::new();
        let mut verdict = Verdict::Pass;
        for (id, filter) in self.early.iter_mut().chain(&mut self.normal) {
            if failed.contains(id) {
                continue;
            }
            match catch_unwind(AssertUnwindSafe(|| filter.on_input(input, self.front.as_deref()))) {
                Ok(Verdict::Pass) => {}
                Ok(decided) => {
                    verdict = decided;
                    break;
                }
                Err(panic) => {
                    (self.on_failure)(*id, panic_text(&*panic));
                    failed.push(*id);
                }
            }
        }
        for id in failed {
            self.apply(Change::Remove(id));
        }
        verdict
    }

    fn apply(&mut self, change: Change) {
        match change {
            Change::Add { id, slot, filter } => {
                let filters = match slot {
                    FilterSlot::Early => &mut self.early,
                    FilterSlot::Normal => &mut self.normal,
                };
                let at = filters.partition_point(|(other, _)| *other <= id);
                filters.insert(at, (id, filter));
            }
            Change::Remove(id) => {
                self.early.retain(|(other, _)| *other != id);
                self.normal.retain(|(other, _)| *other != id);
            }
            Change::Front(front) => self.front = front,
        }
    }
}

pub(crate) fn panic_text(panic: &(dyn Any + Send)) -> String {
    panic
        .downcast_ref::<&str>()
        .map(|text| (*text).to_owned())
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown error".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use nitfix_core::{CATALOG, Key, Mods, Synth};
    use std::sync::{Arc, Mutex, mpsc};

    struct Fixed {
        name: &'static str,
        verdict: Verdict,
        seen: Arc<Mutex<Vec<&'static str>>>,
    }

    impl InputFilter for Fixed {
        fn on_input(&mut self, _: &Input, front: Option<&str>) -> Verdict {
            assert_eq!(front, Some("app"), "boom");
            self.seen.lock().unwrap().push(self.name);
            self.verdict.clone()
        }
    }

    const MOVE: Input = Input::MouseMoved { at: (0.0, 0.0) };

    #[test]
    fn early_filters_run_first_and_the_first_decision_wins() {
        let (tx, rx) = mpsc::channel();
        let mut router = Router::new(rx, |id, error| panic!("{id:?} failed: {error}"));
        let seen = Arc::new(Mutex::new(Vec::new()));
        let add = |index: usize, slot, name, verdict| {
            let filter = Box::new(Fixed { name, verdict, seen: seen.clone() });
            tx.send(Change::Add { id: CATALOG[index].id, slot, filter }).unwrap();
        };
        let replace = Verdict::Replace(vec![Synth::KeyTap { key: Key(1), mods: Mods::default() }]);
        tx.send(Change::Front(Some("app".into()))).unwrap();
        add(2, FilterSlot::Normal, "last", Verdict::Consume);
        add(1, FilterSlot::Normal, "decides", replace.clone());
        add(0, FilterSlot::Normal, "first", Verdict::Pass);
        add(2, FilterSlot::Early, "early", Verdict::Pass);
        assert_eq!(router.route(&MOVE), replace);
        assert_eq!(*seen.lock().unwrap(), ["early", "first", "decides"]);
        tx.send(Change::Remove(CATALOG[1].id)).unwrap();
        assert_eq!(router.route(&MOVE), Verdict::Consume);
        tx.send(Change::Remove(CATALOG[2].id)).unwrap();
        assert_eq!(router.route(&MOVE), Verdict::Pass);
    }

    #[test]
    fn a_panicking_filter_is_removed_and_the_others_still_run() {
        struct Broken;
        impl InputFilter for Broken {
            fn on_input(&mut self, _: &Input, _: Option<&str>) -> Verdict {
                panic!("broken filter")
            }
        }
        let (tx, rx) = mpsc::channel();
        let (failures, failed) = mpsc::channel();
        let mut router = Router::new(rx, move |id, error| failures.send((id, error)).unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        tx.send(Change::Front(Some("app".into()))).unwrap();
        tx.send(Change::Add { id: CATALOG[0].id, slot: FilterSlot::Early, filter: Box::new(Broken) }).unwrap();
        let filter = Box::new(Fixed { name: "ok", verdict: Verdict::Consume, seen });
        tx.send(Change::Add { id: CATALOG[1].id, slot: FilterSlot::Normal, filter }).unwrap();
        assert_eq!(router.route(&MOVE), Verdict::Consume);
        assert_eq!(router.route(&MOVE), Verdict::Consume);
        assert_eq!(failed.try_iter().collect::<Vec<_>>(), [(CATALOG[0].id, "broken filter".to_owned())]);
    }
}
