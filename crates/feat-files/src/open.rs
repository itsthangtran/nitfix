//! Items that hand the selection to another app, a shortcut or a share service.

use crate::{
    clip, finder_ui, jobs, kinds, share_menu,
    tool::{Fact, Form, Look, Refresh, Spec, Task, count, extension, flag, list, option, said, switch, text, with_arg},
};
use anyhow::{Context, Result, anyhow, bail};
use nitfix_core::{Output, ipc::MenuEntry, settings::Control};
use nitfix_platform::{apps, log, panels, process, sharing};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

pub const NEW_WINDOW: Spec = Spec::new(|task| {
    finder_ui::open_windows(task.items()?)?;
    Ok(Output::default())
})
.menu(|look| {
    look.entry_if(look.all(|fact| matches!(fact.form, Form::Folder) || is_linked_folder(fact)), "macwindow.badge.plus")
});
pub const FOLDER_WITH: Spec = Spec::new(|task| {
    let app = task.arg("app").context("Choose an app from the menu")?;
    let bundle = apps::bundle_id(Path::new(app)).with_context(|| format!("{app} is not an app"))?;
    apps::open_paths(task.items()?, Some(&bundle))?;
    Ok(Output::default())
})
.menu(folder_with_menu);
pub const IN_APP: Spec = Spec::new(|task| {
    let bundle = task.arg("app").context("Choose an app from the menu")?;
    let paths = if task.paths.is_empty() { vec![task.folder()?] } else { task.paths.clone() };
    apps::open_paths(&paths, Some(bundle))?;
    Ok(Output::default())
})
.menu(in_app_menu)
.options(|_| vec![option("apps", "Apps", Control::AppList)]);
pub const TERMINAL: Spec = Spec::new(terminal_run).menu(terminal_menu).options(|_| {
    let known = TERMINALS.iter().map(|terminal| (terminal.name.to_owned(), terminal.name.to_owned()));
    let choices = [("auto".to_owned(), "Running or installed".to_owned())].into_iter().chain(known).collect();
    vec![option("terminal", "Terminal", Control::Choice { default: "auto".into(), choices })]
});
pub const EMAIL: Spec = Spec::new(email_run).menu(|look| look.entry_if(look.has_items(), "envelope"));
pub const AIRDROP: Spec =
    Spec::new(airdrop_run).menu(|look| look.entry_if(look.has_items(), "dot.radiowaves.left.and.right"));
pub const SHARE: Spec = Spec::new(share_run)
    .menu(|look| {
        let hidden =
            [("hide-airdrop", sharing::AIRDROP), ("hide-messages", sharing::MESSAGES), ("hide-mail", sharing::MAIL)];
        let services = services(look)
            .into_iter()
            .filter(|service| !hidden.iter().any(|(key, id)| *id == service.id && flag(look.options, key, false)));
        let rows = services
            .map(|service| with_arg(look.row(service.title, "square.and.arrow.up"), json!({ "service": service.id })))
            .collect();
        look.submenu("square.and.arrow.up", rows)
    })
    .options(|_| {
        vec![
            switch("hide-airdrop", "Leave out AirDrop", false),
            switch("hide-messages", "Leave out Messages", false),
            switch("hide-mail", "Leave out Mail", false),
        ]
    })
    .start(|_, _| jobs::background(warm_services));
pub const INLINE_SHARE: Spec = Spec::new(share_run)
    .menu(|look| {
        let services = services(look).into_iter().filter(|service| inline_shown(look.options, &service.id));
        services
            .map(|service| with_arg(look.row(service.title, "square.and.arrow.up"), json!({ "service": service.id })))
            .collect()
    })
    .options(|_| {
        let known = KNOWN_SERVICES.lock().unwrap_or_else(PoisonError::into_inner);
        known.iter().map(|(id, title)| switch(&service_key(id), title, id == NOTES)).collect()
    })
    .start(|_, refresh| {
        jobs::background(move || {
            warm_services();
            refresh();
        });
    });
pub const SHORTCUT: Spec = Spec::new(shortcut_run)
    .menu(|look| {
        if !look.has_items() {
            return Vec::new();
        }
        refresh_shortcuts(None);
        let shortcuts = SHORTCUTS.lock().unwrap_or_else(PoisonError::into_inner);
        let rows = shortcuts
            .list
            .iter()
            .map(|(id, title)| with_arg(look.row(title.as_str(), "square.stack.3d.up"), json!({ "shortcut": id })));
        look.submenu("square.stack.3d.up", rows.collect())
    })
    .start(|_, _| refresh_shortcuts(None));
/// Services have no submenu, so the shortcut is an option.
pub const SHORTCUT_SERVICE: Spec = Spec::new(shortcut_run)
    .options(|_| {
        let shortcuts = SHORTCUTS.lock().unwrap_or_else(PoisonError::into_inner);
        let choices = [("ask".to_owned(), "Ask each time".to_owned())]
            .into_iter()
            .chain(shortcuts.list.iter().cloned())
            .collect();
        vec![option("shortcut", "Shortcut", Control::Choice { default: "ask".into(), choices })]
    })
    .start(|_, refresh| refresh_shortcuts(Some(refresh)));
pub const OPEN_URLS: Spec = Spec::new(|task| {
    let urls = urls(task)?;
    for url in &urls {
        apps::open_url(url)?;
    }
    Ok(said(urls.join("\n")))
})
.without_files();
pub const COPY_URLS: Spec = Spec::new(|task| clip::copy(urls(task)?.join("\n"))).without_files();

const NOTES: &str = "com.apple.Notes.SharingExtension";

fn is_linked_folder(fact: &Fact) -> bool {
    fact.form == Form::Symlink && fact.path.is_dir()
}

fn app_name(app: &Path) -> String {
    app.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

fn folder_with_menu(look: &Look) -> Vec<MenuEntry> {
    let Some(fact) = look.facts.first().filter(|_| look.all(|fact| fact.form == Form::Folder)) else {
        return Vec::new();
    };
    let mut names = BTreeSet::new();
    let rows = apps::handlers_for_file(&fact.path)
        .into_iter()
        .filter(|app| app.file_name().is_some_and(|name| name != "Finder.app") && names.insert(app_name(app)))
        .map(|app| with_arg(look.row(app_name(&app), "app"), json!({ "app": app })))
        .collect();
    look.submenu("arrow.up.forward.app", rows)
}

/// The saved apps, or every known code editor on this Mac until the user saves a list.
fn chosen_apps(options: &Value) -> Vec<(String, PathBuf)> {
    let bundles =
        list(options, "apps").unwrap_or_else(|| kinds::code_editors().iter().map(|id| (*id).to_owned()).collect());
    bundles.into_iter().filter_map(|bundle| apps::locate(&bundle).map(|app| (bundle, app))).collect()
}

fn in_app_menu(look: &Look) -> Vec<MenuEntry> {
    let chosen = chosen_apps(look.options);
    if chosen.is_empty() || !(look.has_items() || look.container.is_some()) {
        return Vec::new();
    }
    // Reads only the first bytes of a few files, and only when an editor could show up.
    let editable = look.container.is_some()
        || look
            .facts
            .iter()
            .take(20)
            .all(|fact| fact.form == Form::Folder || is_linked_folder(fact) || kinds::is_text(fact));
    // One file of each type answers for the rest.
    let mut seen = BTreeSet::new();
    let samples =
        look.facts.iter().filter(|fact| seen.insert((fact.form == Form::Folder, fact.extension.clone()))).take(10);
    let handlers: Vec<Vec<PathBuf>> = samples.map(|fact| apps::handlers_for_file(&fact.path)).collect();
    chosen
        .into_iter()
        .filter(|(bundle, app)| {
            let editor = editable && kinds::code_editors().contains(&bundle.as_str());
            editor || (!handlers.is_empty() && handlers.iter().all(|apps| apps.contains(app)))
        })
        .map(|(bundle, app)| {
            with_arg(look.row(format!("Open in {}", app_name(&app)), "arrow.up.forward.app"), json!({ "app": bundle }))
        })
        .collect()
}

#[derive(Clone, Copy)]
enum Launch {
    /// The app opens a folder like a document.
    Document,
    /// A new instance gets these arguments, then the folder.
    Arguments(&'static [&'static str]),
}

struct Terminal {
    name: &'static str,
    bundles: &'static [&'static str],
    launch: Launch,
}

const TERMINALS: [Terminal; 11] = {
    const fn terminal(name: &'static str, bundles: &'static [&'static str], launch: Launch) -> Terminal {
        Terminal { name, bundles, launch }
    }
    const WEZTERM: Launch = Launch::Arguments(&["start", "--cwd"]);
    [
        terminal("iTerm", &["com.googlecode.iterm2"], Launch::Document),
        terminal("Ghostty", &["com.mitchellh.ghostty"], Launch::Document),
        terminal("kitty", &["net.kovidgoyal.kitty"], Launch::Arguments(&["--directory"])),
        terminal("WezTerm", &["com.github.wez.wezterm"], WEZTERM),
        terminal("Alacritty", &["org.alacritty", "io.alacritty"], Launch::Arguments(&["--working-directory"])),
        terminal("Warp", &["dev.warp.Warp-Stable"], Launch::Document),
        terminal("Prompt", &["com.panic.prompt.3", "com.panic.Prompt"], Launch::Document),
        terminal("Kaku", &["fun.tw93.kaku"], WEZTERM),
        terminal("Rex", &[], Launch::Document),
        terminal("cmux", &["com.cmuxterm.app"], Launch::Document),
        terminal("Terminal", &["com.apple.Terminal"], Launch::Document),
    ]
};

impl Terminal {
    fn locate(&self) -> Option<PathBuf> {
        self.bundles.iter().find_map(|bundle| apps::locate(bundle)).or_else(|| {
            // For an app whose identifier differs from the one known here.
            let app = PathBuf::from(format!("/Applications/{}.app", self.name));
            app.is_dir().then_some(app)
        })
    }
}

/// The chosen one, else the first that runs, else the first installed. Apple's Terminal is last
/// on the list, so an app the user installed wins.
fn pick_terminal<'a>(
    terminals: &'a [Terminal],
    wanted: Option<&str>,
    running: &dyn Fn(&Path) -> bool,
    locate: &dyn Fn(&Terminal) -> Option<PathBuf>,
) -> Option<(&'a Terminal, PathBuf)> {
    let installed: Vec<_> = terminals.iter().filter_map(|terminal| Some((terminal, locate(terminal)?))).collect();
    let chosen = installed
        .iter()
        .position(|(terminal, _)| wanted == Some(terminal.name))
        .or_else(|| installed.iter().position(|(_, app)| running(app)))
        .unwrap_or(0);
    installed.into_iter().nth(chosen)
}

fn terminal(options: &Value) -> Option<(&'static Terminal, PathBuf)> {
    let running: Vec<PathBuf> = apps::running().into_iter().filter_map(|app| app.path).collect();
    pick_terminal(
        &TERMINALS,
        text(options, "terminal"),
        &|app| running.iter().any(|path| path == app),
        &Terminal::locate,
    )
}

fn terminal_menu(look: &Look) -> Vec<MenuEntry> {
    if look.container.is_none() && !look.all(|fact| fact.form == Form::Folder || is_linked_folder(fact)) {
        return Vec::new();
    }
    terminal(look.options)
        .map(|(terminal, _)| look.row(format!("Open in {}", terminal.name), "terminal"))
        .into_iter()
        .collect()
}

fn terminal_run(task: &Task) -> Result<Output> {
    let (terminal, app) = terminal(&task.options).context("No terminal app was found")?;
    let folders = if task.paths.is_empty() { vec![task.folder()?] } else { task.paths.clone() };
    if !folders.iter().all(|folder| folder.is_dir()) {
        bail!("Select folders only");
    }
    for folder in &folders {
        let args: Vec<&std::ffi::OsStr> = match terminal.launch {
            Launch::Document => vec!["-a".as_ref(), app.as_os_str(), folder.as_os_str()],
            Launch::Arguments(words) => {
                let words = words.iter().map(AsRef::as_ref);
                ["-n".as_ref(), "-a".as_ref(), app.as_os_str(), "--args".as_ref()]
                    .into_iter()
                    .chain(words)
                    .chain([folder.as_os_str()])
                    .collect()
            }
        };
        process::run("/usr/bin/open", &args, Duration::from_secs(30))?;
    }
    Ok(said(terminal.name))
}

const MAIL_WITH_FILES: &str = r#"on run argv
set attached to {}
repeat with one in argv
set end of attached to (POSIX file (contents of one)) as alias
end repeat
tell application "Mail"
set draft to make new outgoing message with properties {visible:true}
repeat with one in attached
tell draft to make new attachment with properties {file name:one} at after the last paragraph of content
end repeat
activate
end tell
end run"#;

#[derive(Debug, PartialEq)]
enum MailRoute {
    /// Mail and most others start a message when asked to open files.
    Open,
    /// Mail opens saved messages instead of attaching them.
    Script,
    Refused,
}

fn mail_route(app: &str, browser: Option<&str>, paths: &[PathBuf]) -> MailRoute {
    if app.starts_with("org.mozilla.thunderbird") || browser == Some(app) {
        return MailRoute::Refused;
    }
    let messages = paths.iter().any(|path| matches!(extension(path).as_str(), "eml" | "emlx" | "mbox"));
    if app == "com.apple.mail" && messages { MailRoute::Script } else { MailRoute::Open }
}

fn email_run(task: &Task) -> Result<Output> {
    let app = sharing::mail_app().context("Choose a default email app first")?;
    let items = task.items()?;
    match mail_route(&app, apps::default_for_scheme("https").as_deref(), items) {
        MailRoute::Open => apps::open_paths(items, Some(&app))?,
        MailRoute::Script => {
            let paths = items
                .iter()
                .map(|path| path.to_str().context("This path cannot be sent to Mail"))
                .collect::<Result<Vec<_>>>()?;
            process::osascript(MAIL_WITH_FILES, &paths, Duration::from_secs(60))?;
        }
        MailRoute::Refused => {
            let name = apps::locate(&app).map_or(app, |app| app_name(&app));
            bail!("{name} cannot start a message with attachments. Choose another default email app.");
        }
    }
    Ok(Output::default())
}

fn airdrop_run(task: &Task) -> Result<Output> {
    let items = task.items()?;
    if share_menu::is_excluded(sharing::AIRDROP)? {
        bail!(
            "AirDrop is turned off in the Share menu. Turn it on again in “Trim the system Share menu”, or in System Settings > General > Login Items & Extensions."
        );
    }
    sharing::airdrop(items)?;
    Ok(Output::default())
}

/// Every share service seen so far, by id.
static KNOWN_SERVICES: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());

type Signature = BTreeSet<(bool, String)>;
/// Which services take which mix of file types. Asking the system each time would slow the menu.
static SERVICES: Mutex<BTreeMap<Signature, (Instant, Vec<sharing::Service>)>> = Mutex::new(BTreeMap::new());
const SERVICES_AGE: Duration = Duration::from_secs(300);

fn load_services(signature: Signature, paths: &[PathBuf]) -> Vec<sharing::Service> {
    let found = sharing::services(paths).unwrap_or_else(|error| {
        log::error(format_args!("share services could not be read: {error:#}"));
        Vec::new()
    });
    if !found.is_empty() {
        let mut known = KNOWN_SERVICES.lock().unwrap_or_else(PoisonError::into_inner);
        known.extend(found.iter().map(|service| (service.id.clone(), service.title.clone())));
        SERVICES.lock().unwrap_or_else(PoisonError::into_inner).insert(signature, (Instant::now(), found.clone()));
    }
    found
}

fn warm_services() {
    for (folder, sample) in
        [(false, "/etc/hosts"), (true, "/Applications"), (false, "/System/Library/CoreServices/DefaultDesktop.heic")]
    {
        if Path::new(sample).exists() {
            load_services([(folder, extension(Path::new(sample)))].into(), &[sample.into()]);
        }
    }
}

fn services(look: &Look) -> Vec<sharing::Service> {
    if !look.has_items() {
        return Vec::new();
    }
    let signature: Signature =
        look.facts.iter().map(|fact| (fact.form == Form::Folder, fact.extension.clone())).collect();
    if let Some((at, found)) = SERVICES.lock().unwrap_or_else(PoisonError::into_inner).get(&signature)
        && at.elapsed() < SERVICES_AGE
    {
        return found.clone();
    }
    // One file of each type is enough to ask about. A late answer serves the next menu.
    let mut seen = Signature::new();
    let samples: Vec<_> = look
        .facts
        .iter()
        .filter(|fact| seen.insert((fact.form == Form::Folder, fact.extension.clone())))
        .map(|fact| fact.path.clone())
        .collect();
    let wanted = signature.clone();
    jobs::within(Duration::from_millis(40), move || load_services(signature, &samples)).unwrap_or_else(|| {
        // The other share item of this menu must not wait again.
        let soon = Instant::now().checked_sub(SERVICES_AGE - Duration::from_secs(1)).unwrap_or_else(Instant::now);
        SERVICES.lock().unwrap_or_else(PoisonError::into_inner).entry(wanted).or_insert((soon, Vec::new()));
        Vec::new()
    })
}

fn service_key(id: &str) -> String {
    format!("service:{id}")
}

fn inline_shown(options: &Value, id: &str) -> bool {
    flag(options, &service_key(id), id == NOTES)
}

fn share_run(task: &Task) -> Result<Output> {
    let service = task.arg("service").context("Choose a share service from the menu")?;
    if service == sharing::AIRDROP {
        return airdrop_run(task);
    }
    sharing::share(task.items()?, service)?;
    Ok(Output::default())
}

struct Shortcuts {
    /// Identifier and name.
    list: Vec<(String, String)>,
    read: Option<Instant>,
}

static SHORTCUTS: Mutex<Shortcuts> = Mutex::new(Shortcuts { list: Vec::new(), read: None });

/// Reads the shortcuts in the background when the list is old, and at once when `refresh` waits.
fn refresh_shortcuts(refresh: Option<Refresh>) {
    let mut shortcuts = SHORTCUTS.lock().unwrap_or_else(PoisonError::into_inner);
    let fresh = shortcuts.read.is_some_and(|read| read.elapsed() < Duration::from_secs(20));
    if fresh && refresh.is_none() {
        return;
    }
    shortcuts.read = Some(Instant::now());
    drop(shortcuts);
    jobs::background(move || match read_shortcuts() {
        Ok(list) => {
            SHORTCUTS.lock().unwrap_or_else(PoisonError::into_inner).list = list;
            if let Some(refresh) = refresh {
                refresh();
            }
        }
        Err(error) => log::error(format_args!("shortcuts could not be read: {error:#}")),
    });
}

fn read_shortcuts() -> Result<Vec<(String, String)>> {
    process::run("/usr/bin/shortcuts", &["list", "--show-identifiers"], Duration::from_secs(20))
        .map(|text| parse_shortcuts(&text))
}

/// Lines such as `Resize Image (0A1B…)`.
fn parse_shortcuts(text: &str) -> Vec<(String, String)> {
    let parse = |line: &str| {
        let (name, id) = line.strip_suffix(')')?.rsplit_once(" (")?;
        (!name.is_empty() && id.len() == 36).then(|| (id.to_owned(), name.to_owned()))
    };
    text.lines().filter_map(parse).collect()
}

fn shortcut_run(task: &Task) -> Result<Output> {
    let items = task.items()?;
    let wanted = task.arg("shortcut").or_else(|| text(&task.options, "shortcut")).filter(|id| *id != "ask");
    let shortcut = match wanted {
        Some(id) => id.to_owned(),
        None => {
            let list = read_shortcuts()?;
            if list.is_empty() {
                bail!("Create a shortcut in the Shortcuts app first");
            }
            let titles: Vec<_> = list.iter().map(|(_, title)| title.clone()).collect();
            let message = format!("Choose the shortcut that gets {}.", count(items.len(), "item"));
            let Some(index) = panels::choose("Run Shortcut", &message, "Run", &titles)? else {
                return Ok(Output::default());
            };
            list[index].0.clone()
        }
    };
    let mut args: Vec<&std::ffi::OsStr> = vec!["run".as_ref(), shortcut.as_ref()];
    for item in items {
        args.extend(["--input-path".as_ref(), item.as_os_str()]);
    }
    // A shortcut may ask questions, so it gets plenty of time.
    process::run("/usr/bin/shortcuts", &args, Duration::from_secs(3600))
        .map_err(|error| anyhow!("The shortcut did not finish: {error:#}"))?;
    Ok(Output::default())
}

/// Lines that are a URL as a whole, otherwise the links found in the line.
fn find_urls(text: &str) -> Result<Vec<String>> {
    let mut found: Vec<String> = Vec::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let links = if is_url(line) { vec![line.to_owned()] } else { sharing::links(line)? };
        for link in links {
            if !found.contains(&link) {
                found.push(link);
            }
        }
    }
    Ok(found)
}

fn is_url(text: &str) -> bool {
    let Some((scheme, rest)) = text.split_once("://") else {
        return text.starts_with("mailto:") && !text.contains(char::is_whitespace);
    };
    let valid = scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
    valid && !rest.is_empty() && !text.contains(char::is_whitespace)
}

fn urls(task: &Task) -> Result<Vec<String>> {
    let urls = find_urls(task.text.as_deref().unwrap_or_default())?;
    if urls.is_empty() { bail!("The text has no links") } else { Ok(urls) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_are_taken_whole_or_found_in_text_once() -> Result<()> {
        let text = "nitfix://run?a=1\nRead https://a.example/x, then https://b.example.\n\nhttps://a.example/x\n";
        assert_eq!(find_urls(text)?, ["nitfix://run?a=1", "https://a.example/x", "https://b.example"]);
        assert!(find_urls("no links")?.is_empty());
        Ok(())
    }

    #[test]
    fn shortcut_names_may_hold_parentheses() {
        let id = "01234567-89AB-CDEF-0123-456789ABCDEF";
        assert_eq!(
            parse_shortcuts(&format!("Resize (small) ({id})\nbroken line\n")),
            [(id.to_owned(), "Resize (small)".to_owned())]
        );
    }

    #[test]
    fn a_running_terminal_wins_unless_one_is_chosen() {
        let installed = |terminal: &Terminal| {
            ["Ghostty", "Warp", "Terminal"].contains(&terminal.name).then(|| PathBuf::from(terminal.name))
        };
        let pick = |wanted, running: &'static str| {
            pick_terminal(&TERMINALS, wanted, &|app| app == Path::new(running), &installed)
                .map(|(terminal, _)| terminal.name)
        };
        assert_eq!(pick(None, "Terminal"), Some("Terminal"));
        assert_eq!(pick(None, ""), Some("Ghostty"));
        assert_eq!(pick(Some("Warp"), "Terminal"), Some("Warp"));
        assert_eq!(pick(Some("kitty"), "Terminal"), Some("Terminal"));
    }

    #[test]
    fn mail_apps_that_cannot_attach_are_refused() {
        let files = [PathBuf::from("a.txt")];
        assert_eq!(mail_route("com.apple.mail", None, &files), MailRoute::Open);
        assert_eq!(mail_route("com.apple.mail", None, &[PathBuf::from("a.EML")]), MailRoute::Script);
        assert_eq!(mail_route("org.mozilla.thunderbird", None, &files), MailRoute::Refused);
        assert_eq!(mail_route("com.google.Chrome", Some("com.google.Chrome"), &files), MailRoute::Refused);
    }
}
