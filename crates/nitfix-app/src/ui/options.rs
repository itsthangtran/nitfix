//! Controls for `OptionSpec`, and the typed reads they share with [`State`].

use super::state::{Command, Slot, State};
use nitfix_core::{
    Kind,
    ipc::FeatureState,
    settings::{Control, Hotkey, OptionSpec},
};
use rune::{El, FileDialogOptions, Tx, col, row};
use rune_kit::{
    Button, IconButton, IconButtonVariant, Kit, NumberField, Select, SelectAppearance, SelectOption, ShortcutRecorder,
    Switch, TextInput, glyphs,
};
use serde_json::Value;
use std::path::{Path, PathBuf};

const FIELD: f32 = 240.0;

fn saved<'a>(state: &'a FeatureState, key: &str) -> Option<&'a Value> {
    state.options.get(key)
}

pub(super) fn string<'a>(state: &'a FeatureState, key: &str) -> Option<&'a str> {
    saved(state, key)?.as_str()
}

pub(super) fn text<'a>(state: &'a FeatureState, key: &str, default: &'a str) -> &'a str {
    string(state, key).unwrap_or(default)
}

pub(super) fn number(state: &FeatureState, key: &str, default: f64) -> f64 {
    saved(state, key).and_then(Value::as_f64).unwrap_or(default)
}

/// Whole numbers are saved as integers, so a feature can read them with `as_u64`.
pub(super) fn number_value(value: f64) -> Value {
    if value.fract() == 0.0 && value.abs() < 9e15 { (value as i64).into() } else { value.into() }
}

pub(super) fn hotkey(state: &FeatureState, key: &str) -> Option<Hotkey> {
    saved(state, key).and_then(|value| serde_json::from_value(value.clone()).ok())
}

pub(super) fn list(state: &FeatureState, key: &str) -> Vec<String> {
    let items = saved(state, key).and_then(Value::as_array);
    items.into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
}

fn decimals(step: f64) -> u8 {
    step.to_string().split_once('.').map_or(0, |(_, digits)| digits.len() as u8)
}

pub(super) fn panel(s: &State, state: &FeatureState, k: &Kit, layer: &mut Vec<El>) -> El {
    let mut panel = col().key("options").w_full().px(12.0).py(4.0).radius(k.radius.md).fill(k.c.layer_02);
    let mut first = true;
    let mut add = |line: El| {
        let line =
            if std::mem::take(&mut first) { line } else { line.border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_muted) };
        panel = std::mem::replace(&mut panel, col()).child(line);
    };
    if state.id.descriptor().kind == Kind::Action {
        add(line("Hotkey", "hotkey-line", recorder(s, (state.id, String::new()), "Hotkey", k), k));
    }
    for spec in &state.specs {
        add(line(&spec.label, &spec.key, control(s, state, spec, k, layer), k));
    }
    panel
}

fn line(label: &str, key: &str, control: El, k: &Kit) -> El {
    row()
        .key(key.to_owned())
        .w_full()
        .min_h(44.0)
        .py(6.0)
        .gap(16.0)
        .center_y()
        .child(
            rune::text(label.to_owned()).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).min_w(0.0).a11y_hidden(),
        )
        .child(control)
}

/// The accessibility identifier of an option's control: `option-<slug>-<key>`.
fn control_key(slot: &Slot) -> String {
    let (id, key) = slot;
    if key.is_empty() { format!("hotkey-{}", id.slug()) } else { format!("option-{}-{key}", id.slug()) }
}

fn control(s: &State, state: &FeatureState, spec: &OptionSpec, k: &Kit, layer: &mut Vec<El>) -> El {
    let slot: Slot = (state.id, spec.key.clone());
    let key = control_key(&slot);
    match &spec.control {
        Control::Switch { default } => {
            let on = saved(state, &spec.key).and_then(Value::as_bool).unwrap_or(*default);
            Switch::new(on)
                .key(key)
                .label(&spec.label)
                .hide_label()
                .track_on_color(k.c.bg_accent)
                .on_toggle(move |s: &mut State| s.set_option(&slot, Value::Bool(!on)))
                .build(k)
        }
        Control::Choice { default, choices } => {
            let open = s.open_choice.as_ref() == Some(&slot);
            let toggled = slot.clone();
            Select::options(key, choices.iter().map(|(value, label)| SelectOption::new(value.as_str(), label.as_str())))
                .label(&spec.label)
                .appearance(SelectAppearance::Field)
                .width(FIELD)
                .current(Some(text(state, &spec.key, default)))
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
        Control::Number { default, min, max, step, unit } => {
            let Some(field) = s.numbers.get(&slot) else { return row() };
            let edited = slot.clone();
            let field = NumberField::new(field)
                .label(&spec.label)
                .range(*min..=*max)
                .step(*step)
                .decimals(decimals(*step))
                .allow_empty(false)
                .controlled_value(Some(number(state, &spec.key, *default)))
                .stepper(true)
                .width(Some(if unit.len() > 4 { 160.0 } else { 120.0 }))
                .on_edit_opt(move |s: &mut State| s.numbers.get_mut(&edited))
                .on_commit(move |s: &mut State, value| {
                    if let Some(value) = value {
                        s.set_option(&slot, number_value(value));
                    }
                });
            if unit.is_empty() { field } else { field.suffix(unit) }.build(k).key(key)
        }
        Control::Text { .. } => {
            let Some(edit) = s.texts.get(&slot) else { return row() };
            TextInput::new(edit)
                .label(&spec.label)
                .width(Some(FIELD))
                .on_edit_opt(move |s: &mut State| s.texts.get_mut(&slot))
                .on_submit(|s: &mut State, _| s.commit_fields())
                .on_blur(|s: &mut State, _| s.commit_fields())
                .build(k)
                .key(key)
        }
        Control::Hotkey => recorder(s, slot, &spec.label, k),
        Control::Folder => single(string(state, &spec.key), short_path, slot, spec, k, choose_folder),
        Control::App => single(string(state, &spec.key), |bundle| app_name(s, bundle), slot, spec, k, choose_app),
        Control::FolderList => many(&list(state, &spec.key), short_path, "Add folder…", slot, spec, k, choose_folder),
        Control::AppList => {
            many(&list(state, &spec.key), |bundle| app_name(s, bundle), "Add app…", slot, spec, k, choose_app)
        }
    }
}

fn recorder(s: &State, slot: Slot, label: &str, k: &Kit) -> El {
    let Some(recorder) = s.recorders.get(&slot) else { return row() };
    let changed = slot.clone();
    ShortcutRecorder::new(control_key(&slot), recorder, move |s: &mut State| {
        s.recorders.entry(slot.clone()).or_default()
    })
    .label(label)
    .width(FIELD)
    .on_change(move |s: &mut State, shortcut, _| {
        let hotkey = shortcut
            .map(crate::hotkey::from_shortcut)
            .transpose()
            .map_err(|error| rune::ShortcutError::InvalidAccelerator(error.to_string()))?;
        s.set_hotkey(&changed, hotkey);
        Ok(())
    })
    .build(k)
}

type Choose = fn(&mut State, Slot, &mut Tx);

fn single(
    value: Option<&str>,
    name: impl Fn(&str) -> String,
    slot: Slot,
    spec: &OptionSpec,
    k: &Kit,
    choose: Choose,
) -> El {
    let key = control_key(&slot);
    let shown = value.map_or_else(|| "Not set".to_owned(), name);
    let color = if value.is_some() { k.c.text_base } else { k.c.text_muted };
    let mut line = row()
        .gap(8.0)
        .center_y()
        .child(rune::text(shown).key("value").font(k.ty.ui).color(color).truncate().max_w(FIELD));
    if value.is_some() {
        let cleared = slot.clone();
        line = line.child(
            remove_button(&format!("Clear {}", spec.label), k)
                .on_press(move |s: &mut State| s.set_option(&cleared, Value::Null)),
        );
    }
    line.child(
        Button::new("Choose…")
            .on_press(move |s: &mut State, tx: &mut Tx| choose(s, slot.clone(), tx))
            .build(k)
            .label(format!("Choose {}", spec.label))
            .key(key),
    )
}

fn many(
    items: &[String],
    name: impl Fn(&str) -> String,
    add: &str,
    slot: Slot,
    spec: &OptionSpec,
    k: &Kit,
    choose: Choose,
) -> El {
    let key = control_key(&slot);
    let mut stack = col().w(FIELD + 60.0).gap(4.0).items_end();
    for item in items {
        let shown = name(item);
        let (removed, slot) = (item.clone(), slot.clone());
        let remove = remove_button(&format!("Remove {shown}"), k)
            .on_press(move |s: &mut State| s.remove_from_list(&slot, &removed));
        stack = stack.child(
            row()
                .key(item.clone())
                .w_full()
                .h(28.0)
                .pl(8.0)
                .pr(4.0)
                .gap(8.0)
                .center_y()
                .radius(k.radius.sm)
                .fill(k.c.bg_base)
                .border(1.0, k.c.border_base)
                .child(rune::text(shown).font(k.ty.ui).color(k.c.text_base).truncate().grow(1.0).min_w(0.0))
                .child(remove),
        );
    }
    stack.child(
        Button::new(add)
            .on_press(move |s: &mut State, tx: &mut Tx| choose(s, slot.clone(), tx))
            .build(k)
            .label(format!("{}: {add}", spec.label))
            .key(key),
    )
}

fn remove_button(label: &str, k: &Kit) -> El {
    IconButton::new(&glyphs::CLOSE).variant(IconButtonVariant::GhostMuted).label(label).build(k)
}

fn choose_folder(_: &mut State, slot: Slot, tx: &mut Tx) {
    let options = FileDialogOptions { title: "Choose a folder".into(), ..FileDialogOptions::default() };
    tx.open_folder(options, move |s: &mut State, answer, _| match answer {
        Ok(Some(path)) => s.add_folder(&slot, path),
        Ok(None) => {}
        Err(error) => s.notice = Some(error.to_string()),
    });
}

fn choose_app(_: &mut State, slot: Slot, tx: &mut Tx) {
    let options = FileDialogOptions {
        title: "Choose an app".into(),
        directory: Some("/Applications".into()),
        ..FileDialogOptions::default()
    }
    .filter("Apps", &["app"]);
    tx.open_file(options, move |s: &mut State, answer, _| match answer {
        Ok(Some(path)) => s.send(Command::ReadApp { slot, path }),
        Ok(None) => {}
        Err(error) => s.notice = Some(error.to_string()),
    });
}

impl State {
    fn add_folder(&mut self, slot: &Slot, path: PathBuf) {
        let Ok(path) = path.into_os_string().into_string() else {
            self.notice = Some("That folder's name cannot be saved. Rename it and try again.".into());
            return;
        };
        self.add_item(slot, path);
    }
}

fn short_path(path: &str) -> String {
    let home = std::env::home_dir();
    match home.and_then(|home| Path::new(path).strip_prefix(home).ok().map(|rest| Path::new("~").join(rest))) {
        Some(short) => short.display().to_string(),
        None => path.to_owned(),
    }
}

fn app_name(s: &State, bundle: &str) -> String {
    s.app_names.get(bundle).cloned().unwrap_or_else(|| bundle.to_owned())
}
