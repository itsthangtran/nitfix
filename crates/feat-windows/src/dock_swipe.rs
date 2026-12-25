//! App Exposé for the app under the pointer instead of the active one.

use crate::{common::background, dock_map::DockMap};
use anyhow::Result;
use nitfix_core::{Feature, FeatureId, FilterSlot, Host, Input, InputFilter, Signal, Verdict};
use nitfix_platform::{
    apps,
    dock::Tile,
    mission_control::{self, Overview, Watch},
    synth,
};
use serde_json::Value;
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const ID: FeatureId = FeatureId::DockSwipeExpose;
/// App Exposé that opens this soon after a key or click was asked for that way, not by a swipe.
const DELIBERATE: Duration = Duration::from_millis(700);

type Moment = Arc<Mutex<Option<Instant>>>;

fn recent(moment: &Moment, span: Duration) -> bool {
    moment.lock().is_ok_and(|moment| moment.is_some_and(|at| at.elapsed() < span))
}

fn now(moment: &Moment) {
    if let Ok(mut moment) = moment.lock() {
        *moment = Some(Instant::now());
    }
}

#[derive(Default)]
pub struct DockSwipe {
    map: Option<Arc<DockMap>>,
    watch: Option<Watch>,
    pressed: Moment,
    /// Our own switch reports a change as well.
    switched: Moment,
}

struct PressFilter {
    map: Arc<DockMap>,
    pressed: Moment,
}

impl InputFilter for PressFilter {
    fn on_input(&mut self, input: &Input, _front: Option<&str>) -> Verdict {
        self.map.observe(input);
        if matches!(input, Input::KeyDown(_) | Input::MouseDown { .. } | Input::MouseUp { .. } | Input::MediaKey { .. })
        {
            now(&self.pressed);
        }
        Verdict::Pass
    }
}

impl Feature for DockSwipe {
    fn id(&self) -> FeatureId {
        ID
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        let map = self.map.get_or_insert_with(DockMap::shared).clone();
        let post = host.poster(ID);
        self.watch = Some(mission_control::watch(move || post("changed", Value::Null))?);
        host.add_filter(ID, FilterSlot::Normal, Box::new(PressFilter { map, pressed: self.pressed.clone() }));
        Ok(())
    }

    fn disable(&mut self, _host: &dyn Host) -> Result<()> {
        self.watch = None;
        self.map = None;
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, _host: &dyn Host) -> Result<()> {
        let Some(map) = &self.map else { return Ok(()) };
        map.signal(signal);
        let Signal::Custom { name: "changed", .. } = signal else { return Ok(()) };
        if recent(&self.pressed, DELIBERATE) || recent(&self.switched, DELIBERATE) {
            return Ok(());
        }
        let (map, switched) = (map.clone(), self.switched.clone());
        background(ID, move || switch(&map, &switched));
        Ok(())
    }
}

/// The app whose windows should show instead.
fn wanted(overview: &Overview, front: Option<&str>, tile: &Tile) -> Option<String> {
    let Overview::AppExpose { windows } = overview else { return None };
    let Tile::App { bundle, running: true } = tile else { return None };
    let shown = windows.first().map(|window| window.bundle.as_str()).or(front);
    (shown != Some(bundle)).then(|| bundle.clone())
}

fn switch(map: &DockMap, switched: &Moment) -> Result<()> {
    let tiles = map.tiles();
    let Some(item) = tiles.at(synth::pointer()) else { return Ok(()) };
    for _ in 0..12 {
        let overview = mission_control::read();
        if matches!(overview, Overview::AppExpose { .. }) {
            let front = apps::frontmost().map(|app| app.bundle);
            if wanted(&overview, front.as_deref(), &item.tile).is_some() {
                now(switched);
                item.show_windows()?;
            }
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use nitfix_platform::{Rect, mission_control::Window};

    #[test]
    fn only_another_running_app_replaces_the_shown_one() {
        let expose = |bundle: &str| Overview::AppExpose {
            windows: vec![Window { id: 1, bundle: bundle.into(), frame: Rect::default() }],
        };
        let tile = |running| Tile::App { bundle: "notes".into(), running };
        assert_eq!(wanted(&expose("mail"), Some("mail"), &tile(true)).as_deref(), Some("notes"));
        assert_eq!(wanted(&expose("notes"), Some("mail"), &tile(true)), None);
        assert_eq!(wanted(&expose("mail"), None, &tile(false)), None);
        assert_eq!(wanted(&Overview::AppExpose { windows: Vec::new() }, Some("notes"), &tile(true)), None);
        assert_eq!(
            wanted(&Overview::MissionControl { windows: Vec::new(), spaces: Vec::new() }, None, &tile(true)),
            None
        );
    }
}
