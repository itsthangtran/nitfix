use super::{
    names,
    state::{Command, State},
    view::{card, paragraph, setting, title},
};
use rune::{El, LoginItemStatus, Tx, col, text};
use rune_kit::{Button, Kit, Switch};

const REPOSITORY: &str = "https://github.com/itsthangtran/nitfix";
/// How many features a permission names before it only counts the rest.
const SHOWN: usize = 4;

pub(super) fn general(s: &State, k: &Kit) -> El {
    // An entry waiting for approval is registered, so the switch must be able to remove it.
    let waiting = s.login == LoginItemStatus::RequiresApproval;
    let on = s.login.is_enabled() || waiting;
    let login = if waiting {
        "macOS is waiting for you to allow this in Login Items."
    } else {
        "Your features start working as soon as you log in."
    };
    let switch = Switch::new(on)
        .key("switch-launch-at-login")
        .label("Launch at login")
        .hide_label()
        .track_on_color(k.c.bg_accent)
        .on_toggle(move |s: &mut State| {
            s.login = if on { LoginItemStatus::Disabled } else { LoginItemStatus::Enabled };
            s.send(Command::LaunchAtLogin(!on));
        })
        .build(k);
    let mut rows = vec![line("launch-at-login", setting(title("Launch at login", k), login, switch, k))];
    if waiting {
        let open = Button::new("Open Login Items")
            .on_press(|s: &mut State| s.send(Command::OpenLoginSettings))
            .build(k)
            .key("open-login-items");
        rows.push(line(
            "approval",
            setting(title("Approval needed", k), "Turn on Nitfix under Open at Login.", open, k),
        ));
    }
    let version = text(env!("CARGO_PKG_VERSION")).font(k.ty.ui).color(k.c.text_muted);
    rows.push(line(
        "version",
        setting(title("Version", k), "Nitfix is free and open source under the MIT license.", version, k),
    ));
    let link = Button::new("Open GitHub")
        .on_press(|s: &mut State, tx: &mut Tx| {
            if let Err(error) = tx.open_url(REPOSITORY) {
                s.notice = Some(error.to_string());
            }
        })
        .build(k)
        .key("open-github");
    rows.push(line(
        "source",
        setting(title("Source code and issues", k), REPOSITORY.trim_start_matches("https://"), link, k),
    ));
    let enabled = s.features.iter().filter(|state| state.enabled).count();
    let intro = match enabled {
        0 => "Every feature starts turned off. Pick a group on the left, or search for what bothers you.".to_owned(),
        1 => "1 feature is on. Actions you turn on also appear in the menu bar.".to_owned(),
        _ => format!("{enabled} features are on. Actions you turn on also appear in the menu bar."),
    };
    col().w_full().gap(12.0).child(paragraph(&intro, k)).child(card(rows.into_iter(), k))
}

pub(super) fn permissions(s: &State, k: &Kit) -> El {
    let rows = names::PERMISSIONS.into_iter().map(|permission| {
        let name = names::permission(permission);
        let users: Vec<&str> = s
            .features
            .iter()
            .filter(|state| state.enabled && state.id.descriptor().needs.contains(&permission))
            .map(|state| state.id.descriptor().title)
            .collect();
        let allowed = s.permissions.contains(&(permission, true));
        let control = if allowed {
            text("Allowed").key("status").font(k.ty.ui_medium).color(k.c.success.fg)
        } else {
            Button::new("Open System Settings")
                .on_press(move |s: &mut State| s.send(Command::AllowPermission(permission)))
                .build(k)
                .label(format!("Allow {name} in System Settings"))
                .key(format!("allow-{name}"))
        };
        let used = match users.len() {
            0 => "Not needed by anything you turned on.".to_owned(),
            count if count > SHOWN => format!("Used by {} and {} more", users[..SHOWN].join(", "), count - SHOWN),
            _ => format!("Used by {}", users.join(", ")),
        };
        let reason = names::with_settings_name(names::permission_reason(permission), permission);
        line(name, setting(title(name, k), &reason, control, k))
            .child(text(used).key("used-by").font(k.ty.small.lh(16.0)).color(k.c.text_muted).wrap().w_full())
    });
    col()
        .w_full()
        .gap(12.0)
        .child(paragraph("Nitfix asks for a permission only when a feature you turn on needs it.", k))
        .child(card(rows, k))
}

pub(super) fn line(name: &str, content: El) -> El {
    col().key(name.to_owned()).role("group").label(name.to_owned()).w_full().py(12.0).gap(6.0).child(content)
}
