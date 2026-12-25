//! Saves the settings of apps as files and loads them again.

use crate::{
    common::{Options, app_list, background},
    desktop,
    quit_apps::valid_id,
    tickets::{self, Ticket},
};
use anyhow::{Context, Result, anyhow, bail};
use nitfix_core::{Feature, FeatureId, Host, Invocation, Output, settings::OptionSpec};
use nitfix_platform::{
    app_lookup, apps, disk_image, log,
    overlay::{self, Question},
    paths, process,
};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    ffi::OsStr,
    fs::{self, OpenOptions},
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
    time::Duration,
};

const EXTENSION: &str = "app-settings";
/// Tells an import which app the settings belong to. Never written to the app.
const MARKER: &str = "NitfixBundleIdentifier";
const LIMIT: Duration = Duration::from_secs(20);

fn tool<S: AsRef<OsStr>>(tool: &str, args: &[S]) -> Result<String> {
    process::run(tool, args, LIMIT)
}

/// A private folder that goes away with its owner.
struct Workspace(PathBuf);

impl Workspace {
    fn new() -> Result<Self> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let folder = std::env::temp_dir().join(format!(
            "nitfix-settings-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&folder)?;
        Ok(Self(folder))
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Saves the settings in a domain, with the marker, as `name` in the folder.
fn export(domain: &str, bundle: &str, name: &str, folder: &Path) -> Result<PathBuf> {
    let workspace = Workspace::new()?;
    let draft = workspace.0.join("settings.plist");
    let settings = tool("/usr/bin/defaults", &["export", domain, "-"])?;
    if settings.contains("<dict/>") && !settings.contains("<key>") {
        bail!("{name} has no settings to export");
    }
    fs::write(&draft, settings)?;
    tool(
        "/usr/bin/plutil",
        &[OsStr::new("-insert"), MARKER.as_ref(), "-string".as_ref(), bundle.as_ref(), draft.as_ref()],
    )?;
    save_new(&fs::read(&draft)?, name, folder)
}

/// Never replaces a file: a taken name gets a number.
fn save_new(data: &[u8], name: &str, folder: &Path) -> Result<PathBuf> {
    let name = name.replace(['/', ':'], "-");
    for number in 1..1000 {
        let suffix = if number == 1 { String::new() } else { format!(" {number}") };
        let path = folder.join(format!("{name}{suffix}.{EXTENSION}"));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                if let Err(error) = file.write_all(data) {
                    let _ = fs::remove_file(&path);
                    return Err(error.into());
                }
                return Ok(path);
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error).with_context(|| format!("{} cannot be written", path.display())),
        }
    }
    bail!("There are too many exports of {name} already")
}

fn app_name(bundle: &str) -> String {
    let path = apps::locate(bundle);
    path.as_deref()
        .and_then(Path::file_stem)
        .map_or_else(|| bundle.to_owned(), |name| name.to_string_lossy().into_owned())
}

/// Installed apps that saved settings, sandboxed or not.
fn apps_with_settings() -> Vec<String> {
    let library = paths::home().join("Library");
    let names = |folder: PathBuf| -> Vec<String> {
        match fs::read_dir(&folder) {
            Ok(entries) => entries.filter_map(|entry| entry.ok()?.file_name().into_string().ok()).collect(),
            Err(error) => {
                log::info(format_args!("{} cannot be listed: {error}", folder.display()));
                Vec::new()
            }
        }
    };
    let plain =
        names(library.join("Preferences")).into_iter().filter_map(|name| Some(name.strip_suffix(".plist")?.to_owned()));
    let all: BTreeSet<String> = plain.chain(names(library.join("Containers"))).filter(|id| valid_id(id)).collect();
    all.into_iter().filter(|id| apps::locate(id).is_some()).collect()
}

#[derive(Debug, PartialEq)]
enum Choice {
    These(Vec<String>),
    All,
    Ask,
}

impl Choice {
    fn read(args: &Value, options: &Options) -> Result<Self> {
        if args.get("all").and_then(Value::as_bool) == Some(true) {
            return Ok(Self::All);
        }
        let Some(wanted) = args.get("apps") else {
            let saved = options.apps("apps");
            return Ok(if saved.is_empty() { Self::Ask } else { Self::These(saved) });
        };
        let named = wanted.as_array().map_or(std::slice::from_ref(wanted), Vec::as_slice);
        let ids = named.iter().map(|app| {
            let text = app.as_str().ok_or_else(|| anyhow!("{app} is not an app"))?;
            app_lookup::find(text)
        });
        let ids = ids.collect::<Result<Vec<_>>>()?;
        if ids.is_empty() { bail!("Choose at least one app") } else { Ok(Self::These(ids)) }
    }
}

pub struct Export;

impl Feature for Export {
    fn id(&self) -> FeatureId {
        FeatureId::ExportAppSettings
    }

    /// A caller that names apps without a ticket gets the files right away.
    ///
    /// `args.apps` holds bundle ids, names or paths, `args.all` takes every app; otherwise the saved apps, or a question.
    fn run(&mut self, invocation: &Invocation, host: &dyn Host) -> Result<Output> {
        if let Some(answer) = tickets::poll(&invocation.args) {
            return answer;
        }
        let choice = Choice::read(&invocation.args, &Options::load(host, self.id()))?;
        let ticket = Ticket::open(&invocation.args);
        let asked = invocation.args.get("apps").is_some();
        if ticket.is_none()
            && asked
            && let Choice::These(apps) = &choice
        {
            return Ok(Output { paths: export_these(apps, &paths::home().join("Downloads"))?, ..Output::default() });
        }
        background(self.id(), move || {
            let result = export_choice(choice);
            if let Some(ticket) = ticket {
                ticket.close(
                    &result
                        .as_ref()
                        .map(|paths| Output { paths: paths.clone(), ..Output::default() })
                        .map_err(|error| anyhow!("{error:#}")),
                );
                return Ok(());
            }
            match result {
                Ok(paths) => paths
                    .first()
                    .map_or(Ok(()), |path| tool("/usr/bin/open", &[OsStr::new("-R"), path.as_ref()]).map(drop)),
                Err(error) => Err(error),
            }
        });
        Ok(Output::default())
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        vec![app_list("apps", "Apps to export without asking")]
    }
}

fn export_choice(choice: Choice) -> Result<Vec<PathBuf>> {
    let downloads = paths::home().join("Downloads");
    let choice = if choice == Choice::Ask { ask_for_apps()? } else { choice };
    match choice {
        Choice::These(apps) => export_these(&apps, &downloads),
        Choice::Ask => Ok(Vec::new()),
        Choice::All => {
            let stamp = tool("/bin/date", &["+%Y-%m-%d at %H.%M.%S"])?;
            let folder = downloads.join(format!("App settings {stamp}"));
            fs::create_dir(&folder)?;
            for bundle in apps_with_settings() {
                // One app without readable settings must not stop the rest.
                if let Err(error) = export(&bundle, &bundle, &app_name(&bundle), &folder) {
                    log::info(format_args!("{bundle} was skipped: {error:#}"));
                }
            }
            if fs::remove_dir(&folder).is_ok() {
                bail!("No app has settings to export");
            }
            Ok(vec![folder])
        }
    }
}

fn ask_for_apps() -> Result<Choice> {
    let buttons = vec!["Choose Apps…".to_owned(), "Export All".to_owned(), "Cancel".to_owned()];
    let text = "Each app becomes one file in your Downloads folder. The files can contain private data that the apps saved in their settings.";
    match overlay::ask(Question {
        title: "Export the settings of which apps?".into(),
        text: text.into(),
        buttons,
        icon: None,
    })? {
        0 => {
            let chosen =
                overlay::choose_files("Choose the apps to export.", "app", Some(Path::new("/Applications")), true)?;
            let ids: Vec<String> = chosen.iter().filter_map(|path| apps::bundle_id(path)).collect();
            Ok(if ids.is_empty() { Choice::Ask } else { Choice::These(ids) })
        }
        1 => Ok(Choice::All),
        _ => Ok(Choice::Ask),
    }
}

/// Fails only when nothing could be exported.
fn export_these(bundles: &[String], folder: &Path) -> Result<Vec<PathBuf>> {
    let (mut made, mut failed) = (Vec::new(), None);
    for bundle in bundles {
        match export(bundle, bundle, &app_name(bundle), folder) {
            Ok(path) => made.push(path),
            Err(error) => {
                log::error(format_args!("{bundle}: {error:#}"));
                failed = Some(error);
            }
        }
    }
    match failed {
        Some(error) if made.is_empty() => Err(error),
        _ => Ok(made),
    }
}

pub struct Import;

impl Feature for Import {
    fn id(&self) -> FeatureId {
        FeatureId::ImportAppSettings
    }

    /// Takes files from `invocation.paths` or asks for them. `args.confirm: false` skips the
    /// question whether to replace the settings.
    fn run(&mut self, invocation: &Invocation, _host: &dyn Host) -> Result<Output> {
        let files = invocation.paths.clone();
        let confirm = invocation.args.get("confirm").and_then(Value::as_bool).unwrap_or(true);
        background(self.id(), move || {
            let files = if files.is_empty() {
                overlay::choose_files(
                    "Choose exported settings to import.",
                    EXTENSION,
                    Some(&paths::home().join("Downloads")),
                    true,
                )?
            } else {
                files
            };
            for file in files {
                if let Err(error) = import(&file, confirm) {
                    let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    overlay::tell(&format!("{name} was not imported"), &format!("{error:#}"))?;
                }
            }
            Ok(())
        });
        Ok(Output::default())
    }
}

/// The app a file belongs to.
fn owner(file: &Path) -> Result<String> {
    let marker = tool(
        "/usr/bin/plutil",
        &[OsStr::new("-extract"), MARKER.as_ref(), "raw".as_ref(), "-o".as_ref(), "-".as_ref(), file.as_ref()],
    );
    let bundle = marker.map_err(|_| anyhow!("This file does not contain exported app settings."))?;
    if valid_id(&bundle) { Ok(bundle) } else { bail!("The file names no valid app.") }
}

fn import(file: &Path, confirm: bool) -> Result<()> {
    let bundle = owner(file)?;
    let name = app_name(&bundle);
    let running = apps::find(&bundle).into_iter().next();
    if confirm {
        let closes = if running.is_some() { " The app quits and opens again." } else { "" };
        let question = Question {
            title: format!("Replace the settings of {name}?"),
            text: format!("The current settings are saved in the Trash first.{closes}"),
            buttons: vec!["Replace".into(), "Cancel".into()],
            icon: apps::locate(&bundle),
        };
        if overlay::ask(question)? != 0 {
            return Ok(());
        }
    }
    let own = std::process::id() as i32;
    let running = running.filter(|app| app.pid != own);
    if let Some(app) = &running {
        desktop::quit_and_wait(app, Duration::from_secs(60))?;
    }
    let result = load(file, &bundle, |backup| {
        let kept = Workspace::new()?;
        let copy = kept.0.join(format!("{name} before import.{EXTENSION}"));
        fs::copy(backup, &copy)?;
        tool(
            "/usr/bin/plutil",
            &[OsStr::new("-insert"), MARKER.as_ref(), "-string".as_ref(), bundle.as_ref(), copy.as_ref()],
        )?;
        disk_image::trash(&copy).map(drop)
    });
    if running.is_some() {
        apps::launch(&bundle, false)?;
    }
    result
}

/// Replaces the settings in a domain. `keep` gets the present ones first; without that nothing
/// changes. A failure puts them back.
fn load(file: &Path, domain: &str, keep: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let workspace = Workspace::new()?;
    let (new, old) = (workspace.0.join("new.plist"), workspace.0.join("old.plist"));
    fs::copy(file, &new)?;
    tool("/usr/bin/plutil", &[OsStr::new("-remove"), MARKER.as_ref(), new.as_ref()])?;
    fs::write(&old, tool("/usr/bin/defaults", &["export", domain, "-"])?)?;
    keep(&old).context("The current settings could not be saved first")?;
    replace(domain, &new).inspect_err(|_| {
        if let Err(error) = replace(domain, &old) {
            log::error(format_args!("the previous settings of {domain} were not restored: {error:#}"));
        }
    })
}

fn replace(domain: &str, settings: &Path) -> Result<()> {
    // An import alone would leave settings that the file does not have.
    let cleared = process::output("/usr/bin/defaults", &["delete", domain], LIMIT)?;
    if cleared.code != Some(0) && !cleared.stderr.contains("not found") && !cleared.stderr.contains("does not exist") {
        bail!("The current settings cannot be removed: {}", cleared.stderr.trim());
    }
    tool("/usr/bin/defaults", &[OsStr::new("import"), domain.as_ref(), settings.as_ref()]).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nitfix_platform::defaults::Domain;
    use serde_json::json;

    /// A preference domain inside a private folder.
    fn domain(workspace: &Workspace, name: &str) -> Result<(String, Domain)> {
        let path = workspace.0.canonicalize()?.join(name).to_string_lossy().into_owned();
        Ok((path.clone(), Domain::app(path)))
    }

    #[test]
    fn exported_settings_replace_others_and_the_old_ones_are_kept() -> Result<()> {
        let folder = Workspace::new()?;
        let (first_path, first) = domain(&folder, "first")?;
        first.write("theme", Some(&json!("dark")))?;
        first.write("sizes", Some(&json!([1, 2.5, {"deep": true}])))?;
        let file = export(&first_path, "com.example.App", "My/App", &folder.0)?;
        assert_eq!(file, folder.0.join("My-App.app-settings"));
        assert_eq!(owner(&file)?, "com.example.App");
        assert_eq!(
            export(&first_path, "com.example.App", "My/App", &folder.0)?,
            folder.0.join("My-App 2.app-settings")
        );

        let (second_path, second) = domain(&folder, "second")?;
        second.write("theme", Some(&json!("light")))?;
        second.write("extra", Some(&json!(1)))?;
        let mut kept = String::new();
        load(&file, &second_path, |old| {
            kept = fs::read_to_string(old)?;
            Ok(())
        })?;
        assert!(kept.contains("light") && kept.contains("extra"));
        assert_eq!(second.read("theme")?, Some(json!("dark")));
        assert_eq!(second.read("sizes")?, Some(json!([1, 2.5, {"deep": true}])));
        assert_eq!((second.read("extra")?, second.read(MARKER)?), (None, None));
        Ok(())
    }

    #[test]
    fn nothing_changes_without_a_backup_or_with_a_foreign_file() -> Result<()> {
        let folder = Workspace::new()?;
        let (path, settings) = domain(&folder, "app")?;
        settings.write("theme", Some(&json!("dark")))?;
        let file = export(&path, "com.example.App", "App", &folder.0)?;
        settings.write("theme", Some(&json!("light")))?;
        assert!(load(&file, &path, |_| bail!("no room")).is_err());
        assert_eq!(settings.read("theme")?, Some(json!("light")));
        let foreign = folder.0.join("foreign.app-settings");
        fs::write(&foreign, "not a property list")?;
        assert!(owner(&foreign).is_err());
        assert!(load(&foreign, &path, |_| Ok(())).is_err());
        assert_eq!(settings.read("theme")?, Some(json!("light")));
        Ok(())
    }

    #[test]
    fn files_that_name_the_global_domain_or_a_path_are_refused() -> Result<()> {
        let folder = Workspace::new()?;
        for (number, bundle) in ["NSGlobalDomain", "-g", "/tmp/x"].iter().enumerate() {
            let file = folder.0.join(format!("{number}.app-settings"));
            fs::write(
                &file,
                format!("<plist version=\"1.0\"><dict><key>{MARKER}</key><string>{bundle}</string></dict></plist>"),
            )?;
            assert!(owner(&file).is_err(), "{bundle}");
        }
        Ok(())
    }

    #[test]
    fn arguments_win_over_saved_apps() -> Result<()> {
        let saved = Options::from(json!({"apps": ["com.saved"]}));
        assert_eq!(
            Choice::read(&json!({"apps": ["TextEdit"]}), &saved)?,
            Choice::These(vec!["com.apple.TextEdit".into()])
        );
        assert_eq!(Choice::read(&json!({"all": true}), &saved)?, Choice::All);
        assert_eq!(Choice::read(&Value::Null, &saved)?, Choice::These(vec!["com.saved".into()]));
        assert_eq!(Choice::read(&Value::Null, &Options::default())?, Choice::Ask);
        assert!(Choice::read(&json!({"apps": []}), &saved).is_err());
        assert!(Choice::read(&json!({"apps": ["-g"]}), &saved).is_err());
        Ok(())
    }
}
