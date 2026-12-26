use super::{
    first_run, names, settings,
    state::{Command, Need, Screen, State},
};
use rune::{Color, Cx, El, ScrollSpec, col, icon, oklch, row, text};
use rune_kit::{Button, ButtonVariant, Callout, Kit, Switch, glyphs};

fn kit(cx: &Cx<State>) -> Kit {
    let mut k = Kit::neutral(cx.system_dark());
    let accent = cx.accent();
    k.c.bg_accent = accent;
    k.c.text_accent = accent;
    k.c.icon_accent = accent;
    k.c.border_focus = cx.focus_color();
    if k.dark {
        // The neutral kit gives buttons almost the colour they sit on.
        k.c.bg_button_neutral = oklch(0.36, 0.0, 0.0);
        k.c.pressed = Color::WHITE.alpha(0.12);
    } else {
        // Its white "off" track disappears on a white card.
        k.c.layer_04 = oklch(0.8, 0.0, 0.0);
        k.c.layer_02 = k.c.layer_01;
    }
    if cx.system_increased_contrast() { k.increased_contrast() } else { k }
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let k = kit(cx);
    let mut layer = Vec::new();
    let screen = match &s.screen {
        Screen::Welcome(chosen) => first_run::welcome(chosen, &k),
        Screen::Access => first_run::access(s, &k),
        Screen::Settings => settings::page(s, &k, &mut layer),
    };
    rune_kit::root(screen.fill(k.c.layer_01), layer)
}

/// The scrolling part of a screen. A new key starts at its top.
pub(super) fn scroll(key: &str, s: Option<&State>, body: El, k: &Kit) -> El {
    let mut page = col().w_full().px(20.0).py(20.0).gap(16.0);
    if let Some(notice) = s.and_then(|s| s.notice.as_ref()) {
        page = page.child(
            Callout::warning().description(notice).on_close(|s: &mut State| s.notice = None).build(k).key("notice"),
        );
    }
    let area = col().key(key.to_owned()).w_full().h_full().scroll(ScrollSpec { stick_bottom: false });
    k.scroll_bar(area.child(page.child(body)))
}

pub(super) fn heading(label: &str, k: &Kit) -> El {
    text(label.to_owned()).font(k.ty.ui_medium).color(k.c.text_base).role("heading")
}

pub(super) fn paragraph(words: &str, k: &Kit) -> El {
    text(words.to_owned()).font(k.ty.ui).color(k.c.text_muted).wrap().w_full()
}

pub(super) fn small(words: &str, k: &Kit) -> El {
    text(words.to_owned()).font(k.ty.small.lh(16.0)).color(k.c.text_muted).wrap().w_full()
}

pub(super) fn card(rows: impl Iterator<Item = El>, k: &Kit) -> El {
    col().w_full().px(16.0).radius(k.radius.lg).fill(k.c.bg_base).border(1.0, k.c.border_base).children(
        rows.enumerate().map(
            |(index, row)| if index == 0 { row } else { row.border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_muted) },
        ),
    )
}

pub(super) fn title(label: &str, k: &Kit) -> El {
    text(label.to_owned()).font(k.ty.ui_medium).color(k.c.text_base).wrap()
}

/// The visible name is the title of its row.
pub(super) fn switch(on: bool, label: &str, k: &Kit) -> Switch {
    Switch::new(on).label(label).hide_label().track_on_color(k.c.bg_accent)
}

/// One row of a card: title and explanation on the left, one control on the right.
pub(super) fn line(name: &str, title: El, detail: &str, control: El, k: &Kit) -> El {
    let words = col().grow(1.0).min_w(0.0).gap(3.0).child(title).child(small(detail, k));
    let setting = row().w_full().gap(16.0).center_y().child(words).child(control);
    col().key(name.to_owned()).role("group").label(name.to_owned()).w_full().py(10.0).gap(8.0).child(setting)
}

/// What a need is for, with the button that opens the right place while it is missing.
pub(super) fn need_line(s: &State, need: Need, k: &Kit) -> El {
    let (name, reason, command) = match need {
        Need::Permission(permission) => {
            (names::permission(permission), names::permission_reason(permission), Command::AllowPermission(permission))
        }
        Need::FinderExtension => (
            "Finder extension",
            "Shows the Nitfix items when you right-click in Finder.".to_owned(),
            Command::ShowFinderExtension,
        ),
    };
    let control = if s.has(need) {
        row()
            .key("status")
            .gap(6.0)
            .center_y()
            .child(icon(&glyphs::CHECK, 14.0).color(k.c.success.fg).a11y_hidden())
            .child(text("On").font(k.ty.ui_medium).color(k.c.success.fg))
    } else {
        Button::new("Open Settings")
            .variant(ButtonVariant::Neutral)
            .on_press(move |s: &mut State| s.send(command.clone()))
            .build(k)
            .label(format!("Open Settings for {name}"))
            .key(format!("open-{}", name.to_lowercase().replace(' ', "-")))
    };
    line(name, title(name, k), &reason, control, k)
}
