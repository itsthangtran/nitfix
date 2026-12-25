//! Option+N makes an empty text file in the open folder and starts renaming it.

use crate::{
    behavior::{KeyFilter, On, Part, Rule, give_back, spec},
    create,
    ctx::{Ctx, Lane, poll, tap},
    remap::{PLAIN, RETURN},
    view::{self, Focus},
};
use anyhow::{Result, bail};
use nitfix_core::{
    FeatureId, FilterSlot, Host, Mods, Signal,
    settings::{Control, Hotkey, OptionSpec},
};
use nitfix_platform::{apps, finder_events as events, log};
use serde_json::Value;
use std::{
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

const PLACES: &[Focus] = &[Focus::Files, Focus::Desktop];
const DEFAULT_MODS: Mods = Mods { option: true, ..PLAIN };
/// How long someone may take to type a name.
const NAMING: Duration = Duration::from_secs(600);

#[derive(Clone, Debug, PartialEq)]
struct Options {
    extension: String,
    /// `Some(None)` opens with the default app.
    open: Option<Option<String>>,
}

impl Options {
    fn read(options: &Value) -> Self {
        let app = options.get("app").and_then(Value::as_str).filter(|app| !app.is_empty()).map(str::to_owned);
        let open = options.get("open-after-naming").and_then(Value::as_bool).unwrap_or(false);
        Self {
            extension: create::clean_extension(options.get("extension").and_then(Value::as_str).unwrap_or("txt")),
            open: open.then_some(app),
        }
    }
}

fn shortcut(options: &Value) -> (On, Mods) {
    options
        .get("shortcut")
        .and_then(|saved| serde_json::from_value::<Hotkey>(saved.clone()).ok())
        .map_or((On::Letter('n'), DEFAULT_MODS), |hotkey| (On::Key(hotkey.key), hotkey.mods))
}

/// The file's current path, found by its identity because the name just changed.
fn find_renamed(folder: &Path, inode: u64) -> Option<PathBuf> {
    fs::read_dir(folder)
        .ok()?
        .flatten()
        .find(|entry| entry.metadata().is_ok_and(|data| data.ino() == inode))
        .map(|entry| entry.path())
}

fn open_after_naming(path: &Path, app: Option<&str>) -> Result<()> {
    let (Some(folder), inode) = (path.parent(), fs::symlink_metadata(path)?.ino()) else { return Ok(()) };
    let naming = || view::focus() == Focus::Text;
    if poll(Duration::from_secs(2), || naming().then_some(())).is_some() {
        poll(NAMING, || (!naming()).then_some(()));
        // Finder renames right after the field closes.
        std::thread::sleep(Duration::from_millis(200));
    }
    match find_renamed(folder, inode) {
        Some(path) => apps::open_paths(&[path], app),
        None => Ok(()),
    }
}

fn make(options: Options) -> Result<()> {
    let made = events::insertion_folder()
        .map_err(anyhow::Error::from)
        .and_then(|folder| create::new_file(&folder, "untitled", &options.extension, b""));
    let path = match made {
        Ok(path) => path,
        Err(problem) => {
            events::notice("The text file was not created", &format!("{problem:#}"));
            return Err(problem);
        }
    };
    if !create::show(&path) {
        bail!("Finder does not show the new file");
    }
    if !PLACES.contains(&view::focus()) {
        return Ok(());
    }
    tap(RETURN, PLAIN);
    if let Some(app) = options.open {
        // Waiting for the name must not hold up the next new file.
        std::thread::Builder::new().name("nitfix-finder-naming".into()).spawn(move || {
            if let Err(problem) = open_after_naming(&path, app.as_deref()) {
                log::error(format_args!("opening the new file failed: {problem:#}"));
            }
        })?;
    }
    Ok(())
}

#[derive(Default)]
pub struct NewFile {
    lane: Option<Lane>,
}

impl Part for NewFile {
    fn id(&self) -> FeatureId {
        FeatureId::OptionNNewFile
    }

    fn start(&mut self, ctx: &Arc<Ctx>, host: &dyn Host) -> Result<()> {
        self.lane = Some(Lane::new(self.id()));
        let (on, mods) = shortcut(&host.options(self.id()));
        let rules = vec![Rule { on, mods, name: "new", places: PLACES }];
        host.add_filter(self.id(), FilterSlot::Normal, Box::new(KeyFilter::new(ctx, rules, host.poster(self.id()))));
        Ok(())
    }

    fn stop(&mut self, _ctx: &Arc<Ctx>, _host: &dyn Host) -> Result<()> {
        self.lane = None;
        Ok(())
    }

    fn signal(&mut self, signal: &Signal, ctx: &Arc<Ctx>, host: &dyn Host) -> Result<()> {
        let Signal::Custom { data, .. } = signal else { return Ok(()) };
        if !ctx.live(PLACES) {
            return give_back(data);
        }
        if let Some(lane) = &self.lane {
            let options = Options::read(&host.options(self.id()));
            lane.run(move || make(options));
        }
        Ok(())
    }

    fn specs(&self) -> Vec<OptionSpec> {
        vec![
            spec("shortcut", "Shortcut (Option+N when empty)", Control::Hotkey),
            spec("extension", "Default extension", Control::Text { default: "txt".into() }),
            spec("open-after-naming", "Open the file after naming it", Control::Switch { default: false }),
            spec("app", "Open with", Control::App),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::create::tests::Scratch;
    use serde_json::json;

    #[test]
    fn options_have_defaults_and_survive_junk() {
        assert_eq!(Options::read(&Value::Null), Options { extension: "txt".into(), open: None });
        let full = Options::read(&json!({"extension": ".md", "open-after-naming": true, "app": "com.apple.TextEdit"}));
        assert_eq!(full, Options { extension: "md".into(), open: Some(Some("com.apple.TextEdit".into())) });
        assert_eq!(Options::read(&json!({"open-after-naming": true})).open, Some(None));
        assert_eq!(shortcut(&json!({"shortcut": "x"})), (On::Letter('n'), DEFAULT_MODS));
    }

    #[test]
    fn a_renamed_file_is_found_by_identity() {
        let dir = Scratch::new();
        let path = create::new_file(&dir.0, "untitled", "txt", b"").unwrap();
        fs::write(dir.0.join("other"), "").unwrap();
        let inode = fs::metadata(&path).unwrap().ino();
        fs::rename(&path, dir.0.join("notes.md")).unwrap();
        assert_eq!(find_renamed(&dir.0, inode), Some(dir.0.join("notes.md")));
        fs::remove_file(dir.0.join("notes.md")).unwrap();
        assert_eq!(find_renamed(&dir.0, inode), None);
    }
}
