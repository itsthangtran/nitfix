//! Renders Settings with sample data and no engine:
//! `cargo run -p nitfix-app --example preview -- --snap out.png --scene options --theme dark`

#[path = "../tests/sample/mod.rs"]
mod sample;

use nitfix_app::ui::{self, Page, State};
use nitfix_core::Group;
use rune::{App, AppSpec, Chrome};

fn main() {
    let spec = AppSpec::<State> {
        scenes: &[
            ("finder", |s| s.show(Page::Group(Group::Finder))),
            ("search", |s| s.search_for("screenshot")),
            ("no-results", |s| s.search_for("zzzz")),
            ("options", |s| s.reveal(sample::OPTIONS)),
            ("permissions", |s| s.show(Page::Permissions)),
            ("inspector", sample::inspect),
            ("inspector-idle", |s| s.show(Page::ShortcutInspector)),
            ("general", |s| s.show(Page::General)),
            ("shortcuts", |s| s.show(Page::Group(Group::Shortcuts))),
        ],
        families: ui::FONTS,
        ..AppSpec::new("Nitfix Settings", ui::WINDOW, sample_state, ui::view)
    };
    App::new(spec).chrome(Chrome { full_size_content: true, traffic_lights: None, drag_regions: true }).run();
}

fn sample_state() -> State {
    let mut state = State::new(|_| {});
    sample::fill(&mut state);
    state
}
