//! What a person sees before Nitfix does anything, and what macOS has to allow right after.

use super::{
    state::State,
    view::{card, line, need_line, paragraph, scroll, switch, title},
};
use nitfix_core::{CATALOG, FeatureId, Group};
use rune::{El, TextStyle, col, row, text};
use rune_kit::{Button, ButtonVariant, Kit};
use std::collections::BTreeSet;

pub(super) fn welcome(s: &State, chosen: &BTreeSet<FeatureId>, login: bool, k: &Kit) -> El {
    let fixes = CATALOG.iter().filter(|entry| entry.group == Group::Fixes).map(|entry| {
        let id = entry.id;
        let choice = switch(chosen.contains(&id), entry.title, k)
            .on_toggle(move |s: &mut State| s.choose(id))
            .build(k)
            .key(format!("choose-{}", entry.slug));
        line(entry.slug, title(entry.title, k), entry.detail, choice, k)
    });
    let button = Button::new("Turn on")
        .variant(ButtonVariant::Contrast)
        .on_press(|s: &mut State| s.confirm())
        .build(k)
        .key("turn-on");
    let at_login = switch(login, "Launch at login", k)
        .on_toggle(move |s: &mut State| s.choose_login(!login))
        .build(k)
        .key("choose-launch-at-login");
    let label = text("Launch at login").font(k.ty.ui).color(k.c.text_base).a11y_hidden();
    let foot = row().w_full().gap(10.0).center_y().child(at_login).child(label).child(row().grow(1.0)).child(button);
    screen(
        s,
        "Welcome to Nitfix",
        "Choose what to fix on this Mac. You can change it at any time.",
        "scroll-welcome",
        card(fixes, k),
        foot,
        k,
    )
}

pub(super) fn access(s: &State, k: &Kit) -> El {
    let done = s.missing().is_empty();
    let (words, label, variant) = if done {
        ("Everything is ready.", "Done", ButtonVariant::Contrast)
    } else {
        (
            "macOS needs your permission for these. Turn on Nitfix in each place.",
            "Do this later",
            ButtonVariant::Neutral,
        )
    };
    let button = Button::new(label).variant(variant).on_press(|s: &mut State| s.leave()).build(k).key("finish");
    let rows = s.needs().into_iter().map(|need| need_line(s, need, k));
    screen(s, "One more step", words, "scroll-access", card(rows, k), row().w_full().justify_end().child(button), k)
}

/// The foot stays in view while the list scrolls.
fn screen(s: &State, title: &str, words: &str, key: &str, body: El, foot: El, k: &Kit) -> El {
    let font = TextStyle { size: 22.0, ..k.ty.ui_medium }.lh(28.0);
    let title = text(title.to_owned()).font(font).color(k.c.text_base).role("heading");
    let head = col().w_full().px(20.0).pt(20.0).gap(4.0).child(title).child(paragraph(words, k));
    let foot = row().w_full().px(20.0).py(14.0).border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_muted).child(foot);
    let list = col().w_full().grow(1.0).min_h(0.0).child(scroll(key, s, body, k));
    col().w_full().h_full().child(head).child(list).child(foot)
}
