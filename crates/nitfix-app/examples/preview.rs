//! Renders the window with sample data and no engine:
//! `cargo run -p nitfix-app --example preview -- --snap out.png --scene welcome --theme dark`

#[path = "../tests/sample/mod.rs"]
mod sample;

use nitfix_app::ui::{self, State};
use nitfix_core::FeatureId;
use rune::{App, AppSpec};

fn main() {
    let spec = AppSpec::<State> {
        scenes: &[
            ("welcome", |s| *s = sample::first_run(|_| {})),
            ("access", |s| {
                *s = sample::first_run(|_| {});
                s.confirm();
            }),
            ("settings", |_| {}),
            ("missing", |s| s.set_access(Vec::new(), false)),
            ("options", |s| {
                s.expand(FeatureId::QuitOnLastWindow, true);
                s.expand(FeatureId::PickColor, true);
            }),
        ],
        families: ui::FONTS,
        ..AppSpec::new("Nitfix", ui::WINDOW, || sample::state(|_| {}), ui::view)
    };
    App::new(spec).run();
}
