use super::{
    inspector, names, options, pages,
    search::search,
    state::{Command, Page, State, has_options},
};
use nitfix_core::{Descriptor, FeatureId, Kind, ipc::FeatureState};
use rune::{Color, Cx, El, ScrollSpec, col, icon, oklch, row, text};
use rune_kit::{
    Badge, BadgeVariant, Button, ButtonVariant, Callout, Kit, Switch, TextInput, glyphs,
    shell::{Sidebar, SidebarRow, SplitView, Toolbar},
};

fn kit(cx: &Cx<State>) -> Kit {
    let mut k = Kit::neutral(cx.system_dark());
    let accent = cx.accent();
    k.c.bg_accent = accent;
    k.c.text_accent = accent;
    k.c.icon_accent = accent;
    k.c.border_focus = cx.focus_color();
    if k.dark {
        // The neutral kit gives buttons and the selected row almost the colour they sit on.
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
    let query = s.search.text.trim();
    let (title, body) = if query.is_empty() {
        match s.page {
            Page::General => ("General", pages::general(s, &k)),
            Page::Permissions => ("Permissions", pages::permissions(s, &k)),
            Page::ShortcutInspector => ("Shortcut inspector", inspector::page(s, &k)),
            Page::Group(group) => {
                let members = s.features.iter().filter(|state| state.id.descriptor().group == group);
                let mut page = col().w_full().gap(12.0);
                if let Some(note) = names::group_note(group) {
                    page = page.child(paragraph(note, &k));
                }
                (names::group(group), page.child(card(members.map(|state| feature_row(s, state, &k, &mut layer)), &k)))
            }
        }
    } else {
        ("Search results", results(s, query, &k, &mut layer))
    };

    let mut page = col().key("page").w_full().px(24.0).py(20.0).gap(16.0);
    if let Some(notice) = &s.notice {
        page = page.child(
            Callout::warning().description(notice).on_close(|s: &mut State| s.notice = None).build(&k).key("notice"),
        );
    }
    // A new key per page starts each one at its top.
    let scroll_key = if query.is_empty() { format!("scroll-{title}") } else { "scroll-search".to_owned() };
    let scroll =
        col().key(scroll_key).w_full().h_full().scroll(ScrollSpec { stick_bottom: false }).child(page.child(body));
    let shell = SplitView::new(k.scroll_bar(scroll))
        .sidebar(&s.sidebar, |s: &mut State| &mut s.sidebar, sidebar(s, &k))
        .hide_sidebar_toggle()
        .toolbar(Toolbar::new().title(title))
        .titlebar_inset(cx.titlebar_inset())
        .reduced_motion(cx.is_reduced_motion())
        .build(&k);
    rune_kit::root(shell, layer)
}

fn sidebar(s: &State, k: &Kit) -> El {
    let searching = !s.search.text.trim().is_empty();
    let field = TextInput::new(&s.search);
    let field = if s.search.text.is_empty() { field } else { field.clear_button().clear_button_label("Clear search") };
    let field = field
        .label("Search features")
        .placeholder("Search")
        .leading_icon(&glyphs::SEARCH)
        .width(None)
        .on_edit(|s: &mut State| &mut s.search)
        .on_change(|s: &mut State, _| {
            s.commit_fields();
            s.open_choice = None;
        })
        .build(k)
        .key("search");
    let item = |page: Page, name: &str, enabled: usize| {
        let row = SidebarRow::new(name)
            .selected(!searching && s.page == page)
            .on_select(move |s: &mut State, _| s.show(page));
        let row = if enabled > 0 { row.detail(enabled.to_string()) } else { row };
        row.build(k).key(format!("page-{name}"))
    };
    let mut list = Sidebar::new()
        .label("Pages")
        .header(field)
        .row_gap(1.0)
        .child(item(Page::General, "General", 0))
        .child(item(Page::Permissions, "Permissions", 0));
    if s.is_enabled(FeatureId::ShortcutInspector) {
        list = list.child(item(Page::ShortcutInspector, "Shortcut inspector", 0));
    }
    list = list.child(row().h(12.0));
    for (group, enabled) in s.groups() {
        list = list.child(item(Page::Group(group), names::group(group), enabled));
    }
    list.build(k)
}

fn results(s: &State, query: &str, k: &Kit, layer: &mut Vec<El>) -> El {
    let hits: Vec<&FeatureState> = search(query).filter_map(|entry| s.feature(entry.id)).collect();
    if hits.is_empty() {
        return paragraph(&format!("No feature matches “{query}”."), k).key("no-results").role("status");
    }
    let mut page = col().w_full().gap(20.0);
    for group in names::GROUPS {
        let mut members = hits.iter().filter(|state| state.id.descriptor().group == group).peekable();
        if members.peek().is_none() {
            continue;
        }
        page = page.child(
            col()
                .key(names::group(group))
                .w_full()
                .gap(8.0)
                .child(heading(names::group(group), k))
                .child(card(members.map(|state| feature_row(s, state, k, layer)), k)),
        );
    }
    page
}

pub(super) fn heading(label: &str, k: &Kit) -> El {
    text(label.to_owned()).font(k.ty.ui_medium).color(k.c.text_base).role("heading").px(4.0)
}

pub(super) fn paragraph(words: &str, k: &Kit) -> El {
    text(words.to_owned()).font(k.ty.ui).color(k.c.text_muted).wrap().w_full()
}

pub(super) fn card(rows: impl Iterator<Item = El>, k: &Kit) -> El {
    col().w_full().px(16.0).radius(k.radius.lg).fill(k.c.bg_base).border(1.0, k.c.border_base).children(
        rows.enumerate().map(
            |(index, row)| if index == 0 { row } else { row.border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_muted) },
        ),
    )
}

/// Title and explanation on the left, one control on the right.
pub(super) fn setting(title: El, detail: &str, control: El, k: &Kit) -> El {
    row()
        .w_full()
        .gap(16.0)
        .center_y()
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(3.0)
                .child(title)
                .child(text(detail.to_owned()).font(k.ty.small.lh(16.0)).color(k.c.text_muted).wrap().w_full()),
        )
        .child(control)
}

pub(super) fn title(label: &str, k: &Kit) -> El {
    text(label.to_owned()).font(k.ty.ui_medium).color(k.c.text_base).wrap()
}

fn feature_row(s: &State, state: &FeatureState, k: &Kit, layer: &mut Vec<El>) -> El {
    let entry = state.id.descriptor();
    let mut name = row().gap(8.0).center_y().child(title(entry.title, k).shrink().min_w(0.0));
    if !crate::is_verified(entry.slug) {
        name = name.child(Badge::new("Experimental").variant(BadgeVariant::Warning).non_live().build(k));
    }
    let expanded = s.expanded.contains(&state.id);
    let mut out = col().key(entry.slug).role("group").label(entry.title).w_full().py(12.0).gap(10.0).child(setting(
        name,
        entry.detail,
        controls(state, entry, expanded, k),
        k,
    ));
    if let Some(problem) = state.problem.as_deref().filter(|_| state.enabled) {
        out = out.child(problem_line(s, state, problem, k));
    }
    if expanded && state.enabled {
        out = out.child(options::panel(s, state, k, layer));
    }
    out
}

fn controls(state: &FeatureState, entry: &'static Descriptor, expanded: bool, k: &Kit) -> El {
    if entry.kind == Kind::Intent {
        return text("Always available").key("availability").font(k.ty.small).color(k.c.text_muted);
    }
    let (id, on) = (state.id, state.enabled);
    let switch = Switch::new(on)
        .key(format!("switch-{}", entry.slug))
        .label(entry.title)
        .hide_label()
        .track_on_color(k.c.bg_accent)
        .on_toggle(move |s: &mut State| s.enable(id, !on))
        .build(k);
    let mut out = row().gap(12.0).center_y();
    if has_options(state) {
        out = out.child(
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
    out.child(switch)
}

fn problem_line(s: &State, state: &FeatureState, problem: &str, k: &Kit) -> El {
    let (id, slug) = (state.id, state.id.slug());
    let missing = state.id.descriptor().needs.iter().copied().find(|need| s.is_missing(*need));
    let problem = missing.map_or_else(|| problem.to_owned(), |need| names::with_settings_name(problem, need));
    let fix = match missing {
        Some(permission) => Button::new("Open System Settings")
            .on_press(move |s: &mut State| s.send(Command::AllowPermission(permission))),
        None => Button::new("Try again").on_press(move |s: &mut State| s.enable(id, true)),
    };
    row()
        .key("problem")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(icon(&glyphs::WARNING, 16.0).color(k.c.warning.icon).a11y_hidden())
        .child(text(problem).role("status").font(k.ty.small).color(k.c.text_base).wrap().grow(1.0).min_w(0.0))
        .child(fix.build(k).key(format!("fix-{slug}")))
}
