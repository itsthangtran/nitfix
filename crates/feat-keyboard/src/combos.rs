//! Tells features about key combinations without changing them. The hyper key turns events into
//! new ones that later filters never see, so it reports its combinations here itself.

use crate::lock;
use nitfix_core::{FeatureId, Input, InputFilter, KeyEvent, Verdict};
use std::sync::{Arc, Mutex};

type Listener = Arc<dyn Fn(&KeyEvent) + Send + Sync>;

static LISTENERS: Mutex<Vec<(FeatureId, Listener)>> = Mutex::new(Vec::new());

/// Replaces the listener this feature had. Add the returned filter to the host.
pub fn listen(id: FeatureId, listener: impl Fn(&KeyEvent) + Send + Sync + 'static) -> Box<dyn InputFilter> {
    let listener: Listener = Arc::new(listener);
    if let Ok(mut listeners) = LISTENERS.lock() {
        listeners.retain(|(other, _)| *other != id);
        listeners.push((id, listener.clone()));
    }
    Box::new(Listen(listener))
}

pub fn forget(id: FeatureId) {
    if let Ok(mut listeners) = LISTENERS.lock() {
        listeners.retain(|(other, _)| *other != id);
    }
}

/// For the hyper key only.
pub fn report(event: &KeyEvent) {
    if let Ok(listeners) = LISTENERS.lock() {
        listeners.iter().for_each(|(_, listener)| listener(event));
    }
}

struct Listen(Listener);

impl InputFilter for Listen {
    fn on_input(&mut self, input: &Input, _: Option<&str>) -> Verdict {
        if let Input::KeyDown(event) = input
            && !lock::is_active()
        {
            (self.0)(event);
        }
        Verdict::Pass
    }
}
