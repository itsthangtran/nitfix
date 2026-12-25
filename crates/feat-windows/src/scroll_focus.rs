//! Focuses the window under the pointer when it is scrolled.

use crate::{common::background, desktop, window_map::WindowMap};
use anyhow::Result;
use nitfix_core::{Feature, FeatureId, FilterSlot, Host, Input, InputFilter, Mods, Signal, Verdict};
use serde_json::{Value, json};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

const ID: FeatureId = FeatureId::FocusOnScroll;
/// Time an app gets to come forward before a scroll asks again.
const PATIENCE: Duration = Duration::from_millis(600);

#[derive(Default)]
pub struct FocusOnScroll {
    map: Option<Arc<WindowMap>>,
}

struct ScrollFilter {
    map: Arc<WindowMap>,
    post: Box<dyn Fn(&'static str, Value) + Send + Sync>,
    last: Option<(u32, Instant)>,
}

impl InputFilter for ScrollFilter {
    fn on_input(&mut self, input: &Input, front: Option<&str>) -> Verdict {
        // Momentum goes on after the fingers left, maybe over another window.
        let Input::Scroll { at, mods, momentum: false, .. } = input else { return Verdict::Pass };
        if *mods != Mods::default() {
            return Verdict::Pass;
        }
        let scene = self.map.scene();
        let Some(window) = scene.window_at(*at).filter(|window| front != Some(&*window.bundle)) else {
            return Verdict::Pass;
        };
        if self.last.is_none_or(|(id, at)| id != window.id || at.elapsed() >= PATIENCE) {
            self.last = Some((window.id, Instant::now()));
            (self.post)("focus", json!([window.pid, window.id]));
        }
        Verdict::Pass
    }
}

impl Feature for FocusOnScroll {
    fn id(&self) -> FeatureId {
        ID
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        let map = self.map.get_or_insert_with(WindowMap::shared).clone();
        host.add_filter(ID, FilterSlot::Normal, Box::new(ScrollFilter { map, post: host.poster(ID), last: None }));
        Ok(())
    }

    fn disable(&mut self, _host: &dyn Host) -> Result<()> {
        self.map = None;
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, _host: &dyn Host) -> Result<()> {
        if let Some(map) = &self.map {
            map.signal(signal);
        }
        if let Signal::Custom { name: "focus", data } = signal {
            let (pid, window) = serde_json::from_value(data.clone())?;
            background(ID, move || desktop::focus(pid, window));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window_map::{Layer, Scene, sample};
    use nitfix_platform::Rect;
    use std::sync::mpsc;

    #[test]
    fn only_plain_scrolls_over_another_app_focus_and_only_once() {
        let frame = Rect { x: 0.0, y: 0.0, width: 400.0, height: 300.0 };
        let (tx, rx) = mpsc::channel();
        let mut filter = ScrollFilter {
            map: WindowMap::fixed(Scene { layers: vec![Layer::Window(sample::window(5, "notes", frame))] }),
            post: Box::new(move |_, data| tx.send(data).expect("receiver")),
            last: None,
        };
        let mut scroll = |at, mods, momentum, front| {
            assert_eq!(
                filter.on_input(&Input::Scroll { dx: 0.0, dy: 3.0, at, mods, momentum }, Some(front)),
                Verdict::Pass
            );
        };
        let (inside, plain) = ((50.0, 50.0), Mods::default());
        scroll(inside, plain, false, "notes");
        scroll(inside, Mods { control: true, ..plain }, false, "mail");
        scroll(inside, plain, true, "mail");
        scroll((900.0, 50.0), plain, false, "mail");
        assert!(rx.try_recv().is_err());
        scroll(inside, plain, false, "mail");
        scroll(inside, plain, false, "mail");
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [json!([5, 5])]);
    }
}
