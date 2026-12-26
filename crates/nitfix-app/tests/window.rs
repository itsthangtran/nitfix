//! Drives the window headless, the way a person would.

mod sample;

use nitfix_app::ui::{Command, Screen, State, WINDOW, view};
use nitfix_core::{CATALOG, FeatureId, Kind, Permission};
use rune::{Env, Key, KeyEvent, Mods, Runtime, a11y::Toggled};
use serde_json::Value;
use std::{cell::RefCell, rc::Rc, sync::Arc};

type Sent = Rc<RefCell<Vec<Command>>>;

struct Window {
    rt: Runtime<State>,
    sent: Sent,
}

impl Window {
    fn new(state: impl FnOnce(Box<dyn Fn(Command)>) -> State) -> Self {
        let sent = Sent::default();
        let sink = Rc::clone(&sent);
        let state = state(Box::new(move |command| sink.borrow_mut().push(command)));
        let mut rt = Runtime::new(state, view, (WINDOW.0, 2600.0), Env::new(false, 2.0));
        rt.frame(0.0);
        Self { rt, sent }
    }

    fn first_run() -> Self {
        Self::new(sample::first_run)
    }

    fn settings(prepare: impl FnOnce(&mut State)) -> Self {
        Self::new(|send| {
            let mut state = sample::state(send);
            prepare(&mut state);
            state
        })
    }

    fn click(&mut self, key: &str) {
        let (x, y) = self.rt.find(key).unwrap_or_else(|| panic!("{key} is not on screen"));
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        self.settle();
    }

    fn settle(&mut self) {
        for _ in 0..60 {
            self.rt.frame(1.0 / 60.0);
        }
    }

    fn update(&mut self, change: impl FnOnce(&mut State)) {
        self.rt.update(|state, _| change(state));
        self.settle();
    }

    fn shows(&self, words: &str) -> bool {
        self.rt.accessibility_json().to_string().contains(words)
    }

    fn toggled(&self, key: &str) -> Option<Toggled> {
        let tree = self.rt.accessibility_tree();
        tree.nodes.iter().find(|(_, node)| node.author_id() == Some(key)).and_then(|(_, node)| node.toggled())
    }

    fn last_options(&self, id: FeatureId) -> Value {
        match self.sent.borrow().last() {
            Some(Command::SetOptions(sent, options)) if *sent == id => options.clone(),
            other => panic!("expected saved options, got {other:?}"),
        }
    }
}

#[test]
fn the_first_screen_changes_nothing_before_the_button() {
    let mut window = Window::first_run();
    for entry in CATALOG.iter().filter(|entry| entry.kind == Kind::Behavior) {
        let selected = window.toggled(&format!("choose-{}", entry.slug));
        assert_eq!(selected, Some(if entry.recommended { Toggled::True } else { Toggled::False }), "{}", entry.slug);
    }
    window.click("choose-finder-cut-paste");
    window.click("choose-screenshot-copy");
    window.update(State::leave);
    assert_eq!(*window.sent.borrow(), []);
    assert_eq!(window.toggled("choose-finder-cut-paste"), Some(Toggled::False), "the choice was lost");
}

#[test]
fn turning_on_enables_the_choice_and_everything_that_waits_for_a_click() {
    let mut window = Window::first_run();
    window.click("choose-finder-cut-paste");
    window.click("choose-screenshot-copy");
    window.click("turn-on");
    let ids: Vec<_> = CATALOG
        .iter()
        .filter(|entry| match entry.id {
            FeatureId::FinderCutPaste => false,
            FeatureId::ScreenshotCopy => true,
            _ => entry.recommended || entry.kind != Kind::Behavior,
        })
        .map(|entry| entry.id)
        .collect();
    assert_eq!(*window.sent.borrow(), [Command::TurnOn(ids), Command::LaunchAtLogin(true), Command::WatchAccess(true)]);
}

#[test]
fn launch_at_login_can_be_declined_on_the_first_screen() {
    let mut window = Window::first_run();
    window.click("choose-launch-at-login");
    assert_eq!(*window.sent.borrow(), []);
    window.click("turn-on");
    assert!(!window.sent.borrow().iter().any(|command| matches!(command, Command::LaunchAtLogin(_))));
}

#[test]
fn a_failed_login_item_is_reported_after_the_first_run_is_done() {
    let mut window = Window::first_run();
    window.click("turn-on");
    window.update(|state| state.set_notice("macOS refused.".into()));
    assert!(window.shows("macOS refused.") && window.shows("One more step"));
}

#[test]
fn the_permission_step_offers_each_missing_need_until_it_is_met() {
    let mut window = Window::first_run();
    window.click("turn-on");
    window.sent.borrow_mut().clear();
    for key in ["open-accessibility", "open-screen-recording", "open-automation", "open-finder-extension"] {
        window.click(key);
    }
    assert_eq!(
        *window.sent.borrow(),
        [
            Command::AllowPermission(Permission::Accessibility),
            Command::AllowPermission(Permission::ScreenRecording),
            Command::AllowPermission(Permission::Automation),
            Command::ShowFinderExtension,
        ]
    );
    let all = vec![Permission::Accessibility, Permission::ScreenRecording, Permission::Automation];
    window.update(|state| state.set_access(all, true));
    assert!(window.rt.find("open-accessibility").is_none() && window.shows("Everything is ready."));
    window.sent.borrow_mut().clear();
    window.click("finish");
    assert_eq!(*window.sent.borrow(), [Command::WatchAccess(false)]);
    assert!(window.rt.find("switch-finder-cut-paste").is_some());
}

#[test]
fn nothing_missing_skips_the_permission_step() {
    let mut window = Window::first_run();
    window.update(|state| {
        state.set_access(vec![Permission::Accessibility, Permission::ScreenRecording, Permission::Automation], true);
        state.confirm();
        assert_eq!(*state.screen(), Screen::Settings);
    });
}

#[test]
fn the_window_reports_only_what_enabled_features_miss() {
    let mut window = Window::settings(|_| {});
    assert!(window.rt.find("missing").is_none());
    window.update(|state| state.set_access(vec![Permission::Accessibility], true));
    assert!(window.rt.find("open-screen-recording").is_some());
    assert!(window.rt.find("open-accessibility").is_none() && window.rt.find("open-finder-extension").is_none());
    window.click("switch-capture-text");
    window.click("switch-scan-code-screen");
    assert!(window.rt.find("open-screen-recording").is_none(), "nothing enabled needs it any more");
}

#[test]
fn a_switch_turns_a_feature_off_and_on() {
    let mut window = Window::settings(|_| {});
    let key = "switch-green-button-fill";
    window.click(key);
    assert_eq!(window.toggled(key), Some(Toggled::False));
    window.click(key);
    assert_eq!(window.toggled(key), Some(Toggled::True));
    let id = FeatureId::GreenButtonFill;
    assert_eq!(*window.sent.borrow(), [Command::Enable(id, false), Command::Enable(id, true)]);
}

#[test]
fn a_failed_feature_says_why_and_can_be_tried_again() {
    let mut window = Window::settings(|state| {
        let mut features = sample::features(true);
        Arc::make_mut(&mut features)[FeatureId::KeepAwake as usize].problem = Some("macOS said no.".into());
        state.set_features(features);
    });
    assert!(window.shows("macOS said no."));
    window.click("retry-keep-awake");
    assert_eq!(*window.sent.borrow(), [Command::Enable(FeatureId::KeepAwake, true)]);
}

#[test]
fn a_choice_saves_the_value_behind_its_label_and_keeps_other_options() {
    let mut window = Window::settings(|_| {});
    window.click("options-pick-color");
    window.click("option-pick-color-format-trigger");
    let tree = window.rt.accessibility_tree();
    let rgb = tree
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("RGB"))
        .and_then(|(_, node)| node.author_id().map(str::to_owned));
    window.click(&rgb.expect("the menu lists its choices"));
    assert_eq!(window.last_options(FeatureId::PickColor), serde_json::json!({"format": "rgb", "kept": 1}));
}

#[test]
fn a_chosen_app_joins_the_list_once() {
    let id = FeatureId::QuitOnLastWindow;
    let mut window = Window::settings(|state| state.expand(id, true));
    for _ in 0..2 {
        window.update(|state| state.add_app(&(id, "excluded-apps".into()), "com.apple.mail".into(), "Mail".into()));
    }
    assert_eq!(window.sent.borrow().len(), 1);
    assert_eq!(window.last_options(id)["excluded-apps"], serde_json::json!(["com.apple.TextEdit", "com.apple.mail"]));
}

#[test]
fn every_control_has_a_name() {
    let settings = Window::settings(|state| {
        state.set_access(Vec::new(), false);
        state.expand(FeatureId::QuitOnLastWindow, true);
        state.expand(FeatureId::PickColor, true);
    });
    let mut access = Window::first_run();
    access.update(State::confirm);
    for window in [settings, access, Window::first_run()] {
        for (_, node) in &window.rt.accessibility_tree().nodes {
            if node.supports_action(rune::a11y::Action::Click) {
                assert!(
                    node.label().is_some_and(|label| !label.trim().is_empty()),
                    "{:?} has no name",
                    node.author_id()
                );
            }
        }
    }
}

#[test]
fn the_keyboard_reaches_and_flips_a_switch() {
    let mut window = Window::settings(|_| {});
    for key in [Key::Tab, Key::Text(" ".into())] {
        window.rt.key(KeyEvent { key, mods: Mods::default() });
        window.settle();
    }
    assert_eq!(*window.sent.borrow(), [Command::Enable(FeatureId::FinderCutPaste, false)]);
}
