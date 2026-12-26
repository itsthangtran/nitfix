//! Controls for `OptionSpec`, and the typed read they share with [`State`].

use super::state::{Command, Slot, State};
use nitfix_core::{
    FeatureId, Kind,
    ipc::FeatureState,
    settings::{Control, OptionSpec},
};
use rune::{El, FileDialogOptions, Tx, col, row, text};
use rune_kit::{
    Button, IconButton, IconButtonVariant, Kit, Select, SelectAppearance, SelectOption, ShortcutRecorder, glyphs,
};
use serde_json::Value;

const FIELD: f32 = 220.0;

/// The bundle ids saved in a list option.
pub(super) fn apps(state: &FeatureState, key: &str) -> Vec<String> {
    let items = state.options.get(key).and_then(Value::as_array);
    items.into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
}

pub(super) fn panel(s: &State, state: &FeatureState, k: &Kit, layer: &mut Vec<El>) -> El {
    let hotkey = (state.id.descriptor().kind == Kind::Action)
        .then(|| line("Keyboard shortcut", "hotkey-line", recorder(s, state.id, k), k));
    let mut lines: Vec<El> = hotkey.into_iter().collect();
    lines.extend(state.specs.iter().map(|spec| line(&spec.label, &spec.key, control(s, state, spec, k, layer), k)));
    let lines = lines
        .into_iter()
        .enumerate()
        .map(|(index, line)| if index == 0 { line } else { line.border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_muted) });
    col().key("options").w_full().px(12.0).py(4.0).radius(k.radius.md).fill(k.c.layer_02).children(lines)
}

fn line(label: &str, key: &str, control: El, k: &Kit) -> El {
    let label = text(label.to_owned()).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).min_w(0.0).a11y_hidden();
    row().key(key.to_owned()).w_full().min_h(44.0).py(6.0).gap(16.0).center_y().child(label).child(control)
}

fn control(s: &State, state: &FeatureState, spec: &OptionSpec, k: &Kit, layer: &mut Vec<El>) -> El {
    let slot: Slot = (state.id, spec.key.clone());
    let key = format!("option-{}-{}", state.id.slug(), spec.key);
    match &spec.control {
        Control::Choice { default, choices } => {
            let open = s.open_choice.as_ref() == Some(&slot);
            let toggled = slot.clone();
            let current = state.options.get(&spec.key).and_then(Value::as_str).unwrap_or(default);
            Select::options(key, choices.iter().map(|(value, label)| SelectOption::new(value.as_str(), label.as_str())))
                .label(&spec.label)
                .appearance(SelectAppearance::Field)
                .width(FIELD)
                .current(Some(current))
                .open(open)
                .on_toggle(move |s: &mut State| {
                    s.open_choice = (s.open_choice.as_ref() != Some(&toggled)).then(|| toggled.clone())
                })
                .on_close(|s: &mut State| s.open_choice = None)
                .on_choose(move |s: &mut State, value: &str, _: &mut Tx| {
                    s.open_choice = None;
                    s.set_option(&slot, value.into());
                })
                .build(k, layer)
        }
        Control::AppList => app_list(s, &apps(state, &spec.key), slot, key, &spec.label, k),
    }
}

fn recorder(s: &State, id: FeatureId, k: &Kit) -> El {
    let Some(recorder) = s.recorders.get(&id) else { return row() };
    ShortcutRecorder::new(format!("hotkey-{}", id.slug()), recorder, move |s: &mut State| {
        s.recorders.entry(id).or_default()
    })
    .label("Keyboard shortcut")
    .width(FIELD)
    .on_change(move |s: &mut State, shortcut, _| {
        let hotkey = shortcut
            .map(crate::hotkey::from_shortcut)
            .transpose()
            .map_err(|error| rune::ShortcutError::InvalidAccelerator(error.to_string()))?;
        s.set_hotkey(id, hotkey);
        Ok(())
    })
    .build(k)
}

fn app_list(s: &State, apps: &[String], slot: Slot, key: String, label: &str, k: &Kit) -> El {
    let mut stack = col().w(FIELD).gap(4.0).items_end();
    for bundle in apps {
        let name = s.app_names.get(bundle).unwrap_or(bundle);
        let (removed, slot) = (bundle.clone(), slot.clone());
        let remove = IconButton::new(&glyphs::CLOSE)
            .variant(IconButtonVariant::GhostMuted)
            .label(format!("Remove {name}"))
            .build(k)
            .on_press(move |s: &mut State| s.remove_app(&slot, &removed));
        stack = stack.child(
            row()
                .key(bundle.clone())
                .w_full()
                .h(28.0)
                .pl(8.0)
                .pr(4.0)
                .gap(8.0)
                .center_y()
                .radius(k.radius.sm)
                .fill(k.c.bg_base)
                .border(1.0, k.c.border_base)
                .child(text(name.clone()).font(k.ty.ui).color(k.c.text_base).truncate().grow(1.0).min_w(0.0))
                .child(remove),
        );
    }
    stack.child(
        Button::new("Add app…")
            .on_press(move |_: &mut State, tx: &mut Tx| choose_app(slot.clone(), tx))
            .build(k)
            .label(format!("{label}: Add app…"))
            .key(key),
    )
}

fn choose_app(slot: Slot, tx: &mut Tx) {
    let options = FileDialogOptions {
        title: "Choose an app".into(),
        directory: Some("/Applications".into()),
        ..FileDialogOptions::default()
    }
    .filter("Apps", &["app"]);
    tx.open_file(options, move |s: &mut State, answer, _| match answer {
        Ok(Some(path)) => s.send(Command::ReadApp { slot, path }),
        Ok(None) => {}
        Err(error) => s.set_notice(error.to_string()),
    });
}
