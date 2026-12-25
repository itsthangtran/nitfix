//! Drives the Settings window headless, the way a person would.

mod sample;

use nitfix_app::ui::{Command, Page, State, WINDOW, view};
use nitfix_core::{FeatureId, Group};
use rune::{Env, Key, KeyEvent, Mods, Runtime, a11y::Toggled};
use serde_json::Value;
use std::{cell::RefCell, rc::Rc};

struct Window {
    rt: Runtime<State>,
    sent: Rc<RefCell<Vec<Command>>>,
}

impl Window {
    fn new(prepare: impl FnOnce(&mut State)) -> Self {
        let sent = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&sent);
        let mut state = State::new(move |command| sink.borrow_mut().push(command));
        sample::fill(&mut state);
        prepare(&mut state);
        let mut rt = Runtime::new(state, view, (WINDOW.0, 1600.0), Env::new(false, 2.0));
        rt.frame(0.0);
        sent.borrow_mut().clear();
        Self { rt, sent }
    }

    fn click(&mut self, key: &str) {
        let (x, y) = self.rt.find(key).unwrap_or_else(|| panic!("{key} is not on screen"));
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        self.settle();
    }

    fn press(&mut self, key: Key) {
        self.rt.key(KeyEvent { key, mods: Mods::default() });
        self.rt.frame(1.0 / 60.0);
    }

    fn write(&mut self, words: &str) {
        for letter in words.chars() {
            self.press(Key::Text(letter.to_string()));
        }
    }

    fn settle(&mut self) {
        for _ in 0..60 {
            self.rt.frame(1.0 / 60.0);
        }
    }

    fn toggled(&mut self, key: &str) -> Option<Toggled> {
        let tree = self.rt.accessibility_tree();
        tree.nodes.iter().find(|(_, node)| node.author_id() == Some(key)).and_then(|(_, node)| node.toggled())
    }

    fn last_options(&self) -> Value {
        match self.sent.borrow().last() {
            Some(Command::SetOptions(sample::OPTIONS, options)) => options.clone(),
            other => panic!("expected saved options, got {other:?}"),
        }
    }
}

#[test]
fn a_switch_turns_a_feature_on_and_off() {
    let mut window = Window::new(|state| state.show(Page::Group(Group::Toggles)));
    let key = "switch-dark-mode-toggle";
    assert_eq!(window.toggled(key), Some(Toggled::True));
    window.click(key);
    assert_eq!(window.toggled(key), Some(Toggled::False));
    window.click(key);
    assert_eq!(window.toggled(key), Some(Toggled::True));
    let id = FeatureId::DarkModeToggle;
    assert_eq!(*window.sent.borrow(), [Command::Enable(id, false), Command::Enable(id, true)]);
}

#[test]
fn typing_in_search_filters_and_clearing_it_returns_to_the_page() {
    let mut window = Window::new(|state| state.show(Page::Group(Group::Finder)));
    window.click("search");
    window.write("toggle dark");
    assert!(window.rt.find("switch-dark-mode-toggle").is_some());
    assert!(window.rt.find("switch-finder-cut-paste").is_none());
    for _ in 0.."toggle dark".len() {
        window.press(Key::Backspace);
    }
    assert!(window.rt.find("switch-finder-cut-paste").is_some());
}

#[test]
fn editing_one_option_keeps_the_others() {
    let mut window = Window::new(|state| state.reveal(sample::OPTIONS));
    window.click("option-dark-mode-toggle-sound");
    let options = window.last_options();
    assert_eq!(options["sound"], false);
    assert_eq!(options["app"], "com.apple.TextEdit");
}

#[test]
fn text_still_being_typed_is_saved_when_the_page_changes() {
    let mut window = Window::new(|state| state.reveal(sample::OPTIONS));
    window.click("option-dark-mode-toggle-label");
    window.press(Key::End);
    window.write("!");
    assert!(window.sent.borrow().is_empty(), "typing alone must not restart the feature");
    window.rt.update(|state, _| state.show(Page::General));
    let saved = window
        .sent
        .borrow()
        .iter()
        .any(|command| matches!(command, Command::SetOptions(_, options) if options["label"] == "Dark mode!"));
    assert!(saved, "{:?}", window.sent.borrow());
}

#[test]
fn a_chosen_app_joins_the_list_once() {
    let mut window = Window::new(|state| state.reveal(sample::OPTIONS));
    let slot = (sample::OPTIONS, "apps".to_owned());
    for _ in 0..2 {
        let slot = slot.clone();
        window.rt.update(move |state, _| state.add_app(&slot, "com.apple.mail".into(), "Mail".into()));
    }
    assert_eq!(
        window.last_options()["apps"],
        serde_json::json!(["com.apple.Preview", "com.apple.iWork.Keynote", "com.apple.mail"])
    );
}

#[test]
fn a_problem_offers_the_missing_permission() {
    let mut window = Window::new(|state| state.show(Page::Group(Group::Finder)));
    window.click("fix-finder-cut-paste");
    assert_eq!(*window.sent.borrow(), [Command::AllowPermission(nitfix_core::Permission::Accessibility)]);
}

#[test]
fn always_available_actions_have_no_switch() {
    let window = Window::new(|state| state.show(Page::Group(Group::Shortcuts)));
    let tree = window.rt.accessibility_tree();
    let switches = tree.nodes.iter().filter(|(_, node)| node.toggled().is_some()).count();
    assert_eq!(switches, 0);
}

#[test]
fn every_control_has_a_name() {
    for page in [Page::General, Page::Permissions, Page::ShortcutInspector, Page::Group(Group::Toggles)] {
        let window = Window::new(|state| {
            state.reveal(sample::OPTIONS);
            if page != Page::Group(Group::Toggles) {
                state.show(page);
            }
        });
        let tree = window.rt.accessibility_json().to_string();
        assert!(tree.contains("Search features"), "{page:?}");
        let tree = window.rt.accessibility_tree();
        for (_, node) in &tree.nodes {
            if node.supports_action(rune::a11y::Action::Click) {
                assert!(
                    node.label().is_some_and(|label| !label.trim().is_empty()),
                    "{page:?}: {:?} has no name",
                    node.author_id()
                );
            }
        }
    }
}

#[test]
fn choosing_a_folder_saves_its_path() {
    let mut window = Window::new(|state| state.reveal(sample::OPTIONS));
    window.click("option-dark-mode-toggle-folder");
    window.rt.resolve_file_dialog(Some("/Users/Shared/Wallpapers".into())).unwrap();
    window.settle();
    assert_eq!(window.last_options()["folder"], "/Users/Shared/Wallpapers");
}

#[test]
fn a_choice_saves_the_value_behind_its_label() {
    let mut window = Window::new(|state| state.reveal(sample::OPTIONS));
    window.click("option-dark-mode-toggle-mode-trigger");
    let tree = window.rt.accessibility_tree();
    let never = tree
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("Never"))
        .and_then(|(_, node)| node.author_id().map(str::to_owned));
    window.click(&never.expect("the menu lists its choices"));
    assert_eq!(window.last_options()["mode"], "never");
}

#[test]
fn the_keyboard_reaches_and_flips_a_switch() {
    let mut window = Window::new(|state| state.show(Page::Group(Group::Toggles)));
    for _ in 0..12 {
        window.press(Key::Tab);
        window.press(Key::Text(" ".into()));
        if window.sent.borrow().contains(&Command::Enable(FeatureId::DarkModeToggle, false)) {
            return;
        }
    }
    panic!("Tab never reached the switch: {:?}", window.sent.borrow());
}

#[test]
fn the_inspector_starts_shows_a_result_and_stops_when_left() {
    let mut window = Window::new(|state| state.show(Page::ShortcutInspector));
    window.click("inspector-detect");
    assert_eq!(*window.sent.borrow(), [Command::Inspect(true)]);
    window.rt.update(|state, _| state.set_inspection(true, "null"));
    window.settle();
    assert!(window.rt.find("finding").is_none());
    window.rt.update(|state, _| sample::inspect(state));
    window.settle();
    let tree = window.rt.accessibility_json().to_string();
    for shown in [
        "Results for ⇧⌘4",
        "Save picture of selected area as a file",
        "Karabiner",
        "/usr/local/libexec/helper",
        "TextEdit",
    ] {
        assert!(tree.contains(shown), "{shown} is not shown");
    }
    let (x, y) = window.rt.find("app-org.pqrs.Karabiner-tap").expect("the app row");
    window.rt.secondary_down(x, y);
    window.rt.secondary_up(x, y);
    window.settle();
    assert!(window.rt.popup_menu().is_some());
    window.rt.resolve_popup(Some("path")).expect("the menu item");
    window.settle();
    assert_eq!(window.sent.borrow().last(), Some(&Command::Copy("/Applications/Karabiner.app".into())));
    window.click("page-General");
    assert_eq!(window.sent.borrow().last(), Some(&Command::Inspect(false)));
}
