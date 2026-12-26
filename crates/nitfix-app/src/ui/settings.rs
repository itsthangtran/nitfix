//! The one page of the window: what is missing, every feature, and the app itself.

use super::{
    names, options,
    state::{Command, Need, State},
    view::{card, heading, line, need_line, scroll, small, switch, title},
};
use nitfix_core::{Kind, ipc::FeatureState};
use rune::{El, LoginItemStatus, Tx, col, icon, row, text};
use rune_kit::{Badge, BadgeVariant, Button, ButtonVariant, Kit, glyphs};

const REPOSITORY: &str = "https://github.com/itsthangtran/nitfix";

pub(super) fn page(s: &State, k: &Kit, layer: &mut Vec<El>) -> El {
    let mut page = col().w_full().gap(24.0);
    let missing = s.missing();
    if !missing.is_empty() {
        let rows = missing.into_iter().map(|need| need_line(s, need, k));
        page = page
            .child(section("Turn these on to use everything", k).key("missing").role("status").child(card(rows, k)));
    }
    for group in names::GROUPS {
        let rows = s.members(group).map(|state| feature_line(s, state, k, layer));
        let card = card(rows, k);
        page =
            page.child(section(names::group(group), k).child(small(names::group_note(group), k).px(4.0)).child(card));
    }
    page = page.child(section("Nitfix", k).child(card(login_lines(s, k).into_iter(), k))).child(about(k));
    scroll("scroll-settings", Some(s), page, k)
}

fn section(name: &str, k: &Kit) -> El {
    col().key(name.to_owned()).w_full().gap(8.0).child(heading(name, k).px(4.0))
}

fn login_lines(s: &State, k: &Kit) -> Vec<El> {
    // An entry waiting for approval is registered, so the switch must be able to remove it.
    let waiting = s.login == LoginItemStatus::RequiresApproval;
    let on = s.login.is_enabled() || waiting;
    let control = switch(on, "Launch at login", k)
        .key("switch-launch-at-login")
        .on_toggle(move |s: &mut State| {
            s.login = if on { LoginItemStatus::Disabled } else { LoginItemStatus::Enabled };
            s.send(Command::LaunchAtLogin(!on));
        })
        .build(k);
    let mut rows = vec![line(
        "launch-at-login",
        title("Launch at login", k),
        "Your fixes start working as soon as you log in.",
        control,
        k,
    )];
    if waiting {
        let open = Button::new("Open Settings")
            .on_press(|s: &mut State| s.send(Command::OpenLoginSettings))
            .build(k)
            .label("Open Settings for Login Items")
            .key("open-login-items");
        rows.push(line("approval", title("Approval needed", k), "Turn on Nitfix under Open at Login.", open, k));
    }
    rows
}

fn about(k: &Kit) -> El {
    let link = Button::new("Source code")
        .variant(ButtonVariant::GhostMuted)
        .on_press(|s: &mut State, tx: &mut Tx| {
            if let Err(error) = tx.open_url(REPOSITORY) {
                s.set_notice(error.to_string());
            }
        })
        .build(k)
        .key("open-github");
    let version = text(concat!("Nitfix ", env!("CARGO_PKG_VERSION"))).font(k.ty.small).color(k.c.text_muted);
    row().key("about").w_full().px(4.0).center_y().justify_between().child(version).child(link)
}

fn feature_line(s: &State, state: &FeatureState, k: &Kit, layer: &mut Vec<El>) -> El {
    let (id, on, entry) = (state.id, state.enabled, state.id.descriptor());
    let mut name = row().gap(8.0).center_y().child(title(entry.title, k).shrink().min_w(0.0));
    if !crate::is_verified(entry.slug) {
        name = name.child(Badge::new("Experimental").variant(BadgeVariant::Warning).non_live().build(k));
    }
    let expanded = s.expanded.contains(&id);
    let mut controls = row().gap(12.0).center_y();
    // Actions always offer a shortcut.
    if on && (!state.specs.is_empty() || entry.kind == Kind::Action) {
        controls = controls.child(
            Button::new("Options")
                .variant(ButtonVariant::GhostMuted)
                .expanded(expanded)
                .trailing_with(move |color| {
                    icon(if expanded { &glyphs::CHEVRON_UP } else { &glyphs::CHEVRON_DOWN }, 12.0).color(color)
                })
                .on_press(move |s: &mut State| s.expand(id, !expanded))
                .build(k)
                .label(format!("Options for {}", entry.title))
                .key(format!("options-{}", entry.slug)),
        );
    }
    let control = switch(on, entry.title, k)
        .key(format!("switch-{}", entry.slug))
        .on_toggle(move |s: &mut State| s.enable(id, !on))
        .build(k);
    let mut out = line(entry.slug, name, entry.detail, controls.child(control), k).label(entry.title);
    // A missing permission is explained once, at the top of the page.
    let explained = entry.needs.iter().any(|need| !s.has(Need::Permission(*need)));
    if let Some(problem) = state.problem.as_deref().filter(|_| on && !explained) {
        out = out.child(problem_line(state, problem, k));
    }
    if expanded && on {
        out = out.child(options::panel(s, state, k, layer));
    }
    out
}

fn problem_line(state: &FeatureState, problem: &str, k: &Kit) -> El {
    let id = state.id;
    let retry = Button::new("Try again").on_press(move |s: &mut State| s.enable(id, true));
    row()
        .key("problem")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(icon(&glyphs::WARNING, 16.0).color(k.c.warning.icon).a11y_hidden())
        .child(
            text(problem.to_owned()).role("status").font(k.ty.small).color(k.c.text_base).wrap().grow(1.0).min_w(0.0),
        )
        .child(retry.build(k).key(format!("retry-{}", id.slug())))
}
