//! The page of the shortcut inspector: who reacts to a key combination.

use super::{
    pages::line,
    state::{Command, Finding, FoundApp, State},
    view::{card, heading, paragraph, setting, title},
};
use nitfix_core::FeatureId;
use rune::{El, PopupItem, PopupMenu, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Kit};

pub(super) fn page(s: &State, k: &Kit) -> El {
    let page = col().w_full().gap(20.0);
    if !s.is_enabled(FeatureId::ShortcutInspector) {
        let on = Button::new("Turn on")
            .on_press(|s: &mut State| s.enable(FeatureId::ShortcutInspector, true))
            .build(k)
            .key("inspector-enable");
        let off =
            setting(title("The shortcut inspector is off", k), "Turn it on to find out who uses a shortcut.", on, k);
        return page.child(card([line("inspector-off", off)].into_iter(), k));
    }
    let detecting = s.detecting;
    let (label, variant, hint) = if detecting {
        ("Stop", ButtonVariant::Neutral, "Press the shortcut you want to look up. It still does its job.")
    } else {
        ("Detect", ButtonVariant::Contrast, "Find out which shortcut of macOS or which app reacts to a combination.")
    };
    let button = Button::new(label)
        .variant(variant)
        .on_press(move |s: &mut State| s.inspect(!detecting))
        .build(k)
        .key("inspector-detect");
    let state = if detecting { "Waiting for a shortcut" } else { "Who uses a shortcut" };
    let page = page.child(card([line("detect", setting(title(state, k), hint, button, k))].into_iter(), k));
    match &s.finding {
        Some(finding) => page.child(findings(finding, k)),
        None => page,
    }
}

fn findings(finding: &Finding, k: &Kit) -> El {
    let mut uses: Vec<El> = Vec::new();
    if finding.own {
        uses.push(fact("own", "Nitfix", "One of your Nitfix features uses it.", k));
    }
    uses.extend(
        finding.system.iter().map(|name| fact(name, name, "Turned on in System Settings under Keyboard Shortcuts.", k)),
    );
    uses.extend(finding.apps.iter().map(|app| {
        let why = if app.evidence == "tap" { "Sees every key you press." } else { "Reacted right after the press." };
        app_row(app, why, k)
    }));
    let owners = if uses.is_empty() {
        paragraph("Nothing else reacted. The active app may still use it.", k)
    } else {
        card(uses.into_iter(), k)
    };
    let mut out = col()
        .key("finding")
        .w_full()
        .gap(8.0)
        .child(
            row()
                .key("combo")
                .role("status")
                .label(finding.combo.clone())
                .child(heading(&format!("Results for {}", finding.combo), k)),
        )
        .child(owners);
    if let Some(front) = &finding.front {
        out = out
            .child(heading("Active app", k).pt(12.0))
            .child(card([app_row(front, "Got the press first. Its own shortcuts are not checked.", k)].into_iter(), k));
    }
    out.child(paragraph("Right-click an app to show it in Finder or copy its details.", k).pt(4.0)).children(
        finding
            .notes
            .iter()
            .map(|note| text(note.clone()).font(k.ty.small.lh(16.0)).color(k.c.text_muted).wrap().w_full()),
    )
}

fn fact(key: &str, name: &str, why: &str, k: &Kit) -> El {
    line(key, setting(title(name, k), why, row(), k))
}

fn app_row(app: &FoundApp, why: &str, k: &Kit) -> El {
    let (path, bundle) = (app.path.clone(), app.bundle.clone());
    let detail = if bundle.is_empty() { &path } else { &bundle };
    let name = if app.name.is_empty() { detail } else { &app.name };
    let shown = text(detail.clone()).font(k.ty.small).color(k.c.text_muted);
    let has_bundle = !bundle.is_empty();
    line(&format!("app-{detail}-{}", app.evidence), setting(title(name, k), why, shown, k)).on_secondary_press(
        move |_: &mut State, press, tx: &mut Tx| {
            let menu = PopupMenu::new()
                .item(PopupItem::new("reveal", "Show in Finder"))
                .separator()
                .item(PopupItem::new("path", "Copy path"))
                .item(PopupItem::new("bundle", "Copy bundle identifier").enabled(has_bundle));
            let (path, bundle) = (path.clone(), bundle.clone());
            tx.popup_menu(menu, press, move |s: &mut State, picked, _| match picked {
                Some("reveal") => s.send(Command::RevealApp(path)),
                Some("path") => s.send(Command::Copy(path)),
                Some("bundle") => s.send(Command::Copy(bundle)),
                _ => {}
            });
        },
    )
}
