//! Archive old downloads, open calendar files, and lowercase extensions.

use crate::{
    files, jobs,
    settling::{self, Settling, cloud_downloads, is_partial, items, local_downloads, top_item},
    tickets,
    tool::{extension, flag, name, number, option, said, switch, text},
};
use anyhow::{Context, Result, bail};
use nitfix_core::{
    Feature, FeatureId, Host, Invocation, Output, Signal,
    settings::{Control, OptionSpec},
};
use nitfix_platform::{apps, file_meta, log};
use std::{
    collections::HashSet,
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, SystemTime},
};

/// Answers `state` requests of shortcuts. A behavior runs only while its switch is on.
pub fn state_reply(invocation: &Invocation) -> Option<Result<Output>> {
    Some(match invocation.args.get("state")?.as_str() {
        Some("get" | "on") => Ok(said("on")),
        _ => Err(anyhow::anyhow!("Turn this off with its switch in Nitfix")),
    })
}

fn watch(id: FeatureId, host: &dyn Host, dirs: impl IntoIterator<Item = PathBuf>) -> Result<Vec<PathBuf>> {
    host.unwatch(id);
    let dirs: Vec<_> = dirs.into_iter().filter(|dir| dir.is_dir()).collect();
    if dirs.is_empty() {
        bail!("There is no Downloads folder");
    }
    for dir in &dirs {
        host.watch(id, dir.clone());
    }
    Ok(dirs)
}

pub struct Archive;

const ARCHIVE: FeatureId = FeatureId::ArchiveDownloads;
const FIRST_CHECK: Duration = Duration::from_secs(5);
const NEXT_CHECK: Duration = Duration::from_secs(3600);
const IGNORE_TAG: &str = "Nitfix Ignore";

struct ArchivePlan {
    from: PathBuf,
    to: PathBuf,
    age: Duration,
}

impl ArchivePlan {
    fn new(host: &dyn Host) -> Result<Self> {
        let options = host.options(ARCHIVE);
        let to = text(&options, "folder").context("Choose the folder for old downloads first")?;
        let days = number(&options, "days", 30.0).max(1.0);
        Ok(Self { from: local_downloads(), to: to.into(), age: Duration::from_secs_f64(days * 86_400.0) })
    }

    fn is_due(&self, item: &Path, now: SystemTime) -> bool {
        let old = || {
            file_meta::date_added(item)
                .and_then(|added| now.duration_since(added).ok())
                .is_some_and(|age| age >= self.age)
        };
        // The archive may be a folder inside Downloads.
        !is_partial(item)
            && !files::is_folder_note(item)
            && !self.to.starts_with(item)
            && old()
            && !is_ignored(&file_meta::tags(item))
    }

    fn run(&self, now: SystemTime) -> Result<Vec<PathBuf>> {
        let due: Vec<_> = items(&self.from).into_iter().filter(|item| self.is_due(item, now)).collect();
        if due.is_empty() {
            return Ok(due);
        }
        // Only the last folder is created, so a missing disk is not replaced by a folder.
        if let Err(error) = fs::create_dir(&self.to)
            && error.kind() != io::ErrorKind::AlreadyExists
        {
            bail!("{} is not available", name(&self.to));
        }
        files::each(&due, |item| files::move_into(item, &self.to))
    }
}

fn is_ignored(tags: &[String]) -> bool {
    tags.iter().any(|tag| tag.eq_ignore_ascii_case(IGNORE_TAG))
}

/// One pass at a time, since a pass can take longer than the time to the next.
static ARCHIVING: Mutex<()> = Mutex::new(());

fn archive_quietly(host: &dyn Host) -> Result<()> {
    let plan = ArchivePlan::new(host)?;
    jobs::background(move || {
        let Ok(_guard) = ARCHIVING.try_lock() else { return };
        match plan.run(SystemTime::now()) {
            Ok(moved) if moved.is_empty() => {}
            Ok(moved) => log::info(format_args!("archived {} downloads", moved.len())),
            Err(error) => log::error(format_args!("archiving downloads: {error:#}")),
        }
    });
    Ok(())
}

impl Feature for Archive {
    fn id(&self) -> FeatureId {
        ARCHIVE
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        ArchivePlan::new(host)?;
        host.wake_after(ARCHIVE, FIRST_CHECK, 0);
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        if matches!(signal, Signal::Timer { .. } | Signal::DidWake) {
            host.wake_after(ARCHIVE, NEXT_CHECK, 0);
            archive_quietly(host)?;
        }
        Ok(())
    }

    /// Archives now instead of at the next check.
    fn run(&mut self, invocation: &Invocation, host: &dyn Host) -> Result<Output> {
        if let Some(reply) = state_reply(invocation) {
            return reply;
        }
        if let Some(answer) = tickets::poll(&invocation.args) {
            return answer;
        }
        let plan = ArchivePlan::new(host)?;
        jobs::run(ARCHIVE.descriptor().title, &invocation.args, move || {
            plan.run(SystemTime::now()).map(crate::tool::made)
        })
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        vec![
            option("folder", "Move old items to", Control::Folder),
            option(
                "days",
                "Added more than",
                Control::Number { default: 30.0, min: 1.0, max: 3650.0, step: 1.0, unit: "days".into() },
            ),
        ]
    }
}

#[derive(Default)]
pub struct Calendar {
    dirs: Vec<PathBuf>,
    settling: Settling,
    /// Files that were there before, by disk and file number, so a rename does not make them new.
    known: HashSet<(u64, u64)>,
}

const CALENDAR: FeatureId = FeatureId::OpenIcsDownloads;

fn file_number(path: &Path) -> Option<(u64, u64)> {
    fs::symlink_metadata(path).ok().map(|metadata| (metadata.dev(), metadata.ino()))
}

pub fn known_files(dirs: &[PathBuf]) -> HashSet<(u64, u64)> {
    dirs.iter().flat_map(|dir| items(dir)).filter_map(|path| file_number(&path)).collect()
}

pub fn is_known(known: &HashSet<(u64, u64)>, path: &Path) -> bool {
    file_number(path).is_none_or(|number| known.contains(&number))
}

/// Calendar data without reminders. Every other byte stays the same.
fn without_alarms(data: &[u8]) -> Vec<u8> {
    let mut kept = Vec::with_capacity(data.len());
    let mut inside = 0;
    for line in data.split_inclusive(|byte| *byte == b'\n') {
        let text = line.trim_ascii();
        if text.eq_ignore_ascii_case(b"BEGIN:VALARM") {
            inside += 1;
        } else if text.eq_ignore_ascii_case(b"END:VALARM") && inside > 0 {
            inside -= 1;
            continue;
        }
        if inside == 0 {
            kept.extend(line);
        }
    }
    kept
}

fn is_calendar(data: &[u8]) -> bool {
    let head = &data[..data.len().min(1024)];
    head.windows(15).any(|part| part.eq_ignore_ascii_case(b"BEGIN:VCALENDAR"))
}

fn import_folder() -> PathBuf {
    std::env::temp_dir().join("nitfix-calendar")
}

/// The calendar app reads the file at its own pace, so it gets a copy that outlives the original.
fn import(file: &Path, strip: bool) -> Result<()> {
    let data = fs::read(file)?;
    if !is_calendar(&data) {
        bail!("not a calendar file");
    }
    let folder = import_folder();
    clean_imports(&folder, Duration::from_secs(3600));
    let slot = files::place(&folder, &std::process::id().to_string(), true, |path| {
        fs::create_dir_all(path.parent().unwrap_or(path)).and_then(|()| fs::create_dir(path))
    })?;
    let copy = slot.join(name(file));
    fs::write(&copy, if strip { without_alarms(&data) } else { data })?;
    apps::open_paths(&[copy], None)?;
    file_meta::trash(file).map(|_| ())
}

fn clean_imports(folder: &Path, age: Duration) {
    for slot in items(folder) {
        let old =
            fs::metadata(&slot).and_then(|metadata| metadata.modified()).ok().and_then(|time| time.elapsed().ok());
        if old.is_some_and(|old| old > age) {
            let _ = fs::remove_dir_all(slot);
        }
    }
}

impl Feature for Calendar {
    fn id(&self) -> FeatureId {
        CALENDAR
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        self.dirs = watch(CALENDAR, host, [local_downloads(), cloud_downloads()])?;
        self.known = known_files(&self.dirs);
        self.settling = Settling::default();
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        match signal {
            Signal::PathChanged { path } => {
                let direct = top_item(&self.dirs, path).is_some_and(|item| item == *path);
                if direct
                    && extension(path) == "ics"
                    && !is_partial(path)
                    && path.is_file()
                    && !is_known(&self.known, path)
                {
                    self.settling.note(path.clone());
                    self.settling.schedule(CALENDAR, host);
                }
            }
            Signal::Timer { token } if Settling::is_tick(*token) => {
                let strip = flag(&host.options(CALENDAR), "remove-alarms", false);
                for file in self.settling.step(settling::read) {
                    // Never open the same file twice, even when it cannot be trashed.
                    self.known.extend(file_number(&file));
                    jobs::background(move || {
                        if let Err(error) = import(&file, strip) {
                            log::error(format_args!("a downloaded calendar file did not open: {error:#}"));
                        }
                    });
                }
                self.settling.schedule(CALENDAR, host);
            }
            _ => {}
        }
        Ok(())
    }

    fn run(&mut self, invocation: &Invocation, _host: &dyn Host) -> Result<Output> {
        state_reply(invocation).unwrap_or_else(|| Ok(said("on")))
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        vec![switch("remove-alarms", "Remove alarms from events", false)]
    }
}

#[derive(Default)]
pub struct Lowercase {
    dirs: Vec<PathBuf>,
    settling: Settling,
}

const LOWERCASE: FeatureId = FeatureId::LowercaseExtensions;

fn lowercase_name(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    let (stem, extension) = files::split_name(name);
    let lower = extension.to_lowercase();
    (lower != extension).then(|| format!("{stem}{lower}"))
}

fn wants_lowercase(path: &Path) -> bool {
    !is_partial(path)
        && lowercase_name(path).is_some()
        && fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_file())
}

fn lowercase(path: &Path) -> Result<()> {
    let Some(new) = lowercase_name(path) else { return Ok(()) };
    let folder = path.parent().context("The file has no folder")?;
    let target = folder.join(&new);
    // On most disks both spellings name the same file, which an exclusive rename may refuse.
    if file_number(&target).is_some_and(|number| Some(number) == file_number(path)) {
        return Ok(fs::rename(path, target)?);
    }
    files::move_as(path, folder, &new).map(|_| ())
}

impl Feature for Lowercase {
    fn id(&self) -> FeatureId {
        LOWERCASE
    }

    fn enable(&mut self, host: &dyn Host) -> Result<()> {
        self.dirs = watch(LOWERCASE, host, [local_downloads(), cloud_downloads()])?;
        self.settling = Settling::default();
        for item in self.dirs.iter().flat_map(|dir| items(dir)).filter(|item| wants_lowercase(item)) {
            self.settling.note(item);
        }
        self.settling.schedule(LOWERCASE, host);
        Ok(())
    }

    fn on_signal(&mut self, signal: &Signal, host: &dyn Host) -> Result<()> {
        match signal {
            Signal::PathChanged { path } => {
                let direct = top_item(&self.dirs, path).is_some_and(|item| item == *path);
                if direct && wants_lowercase(path) {
                    self.settling.note(path.clone());
                    self.settling.schedule(LOWERCASE, host);
                }
            }
            Signal::Timer { token } if Settling::is_tick(*token) => {
                let ready = self.settling.step(settling::read);
                self.settling.schedule(LOWERCASE, host);
                files::each(&ready, lowercase)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn run(&mut self, invocation: &Invocation, _host: &dyn Host) -> Result<Output> {
        state_reply(invocation).unwrap_or_else(|| Ok(said("on")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::tests::Scratch;

    const DAY: Duration = Duration::from_secs(86_400);

    #[test]
    fn only_old_finished_items_are_archived_and_nothing_is_replaced() -> Result<()> {
        let scratch = Scratch::new();
        let from = scratch.folder("Downloads");
        for file in
            ["Downloads/old.pdf", "Downloads/movie.crdownload", "Downloads/.DS_Store", "Downloads/Archive/old.pdf"]
        {
            scratch.file(file, file);
        }
        let plan = ArchivePlan { to: from.join("Archive"), from, age: 30 * DAY };
        let now = SystemTime::now();
        assert!(plan.run(now + 29 * DAY)?.is_empty());
        assert_eq!(plan.run(now + 31 * DAY)?, [plan.to.join("old 2.pdf")]);
        assert_eq!(fs::read_to_string(plan.to.join("old.pdf"))?, "Downloads/Archive/old.pdf");
        assert!(plan.from.join("movie.crdownload").exists());
        Ok(())
    }

    #[test]
    fn a_missing_archive_disk_keeps_the_downloads() {
        let scratch = Scratch::new();
        let file = scratch.file("Downloads/old.pdf", "x");
        let plan = ArchivePlan { from: scratch.0.join("Downloads"), to: scratch.0.join("Disk/Archive"), age: DAY };
        assert!(plan.run(SystemTime::now() + 2 * DAY).is_err());
        assert!(file.exists());
    }

    #[test]
    fn tagged_items_stay() {
        assert!(is_ignored(&["Red".into(), "nitfix ignore".into()]));
        assert!(!is_ignored(&["Ignore".into()]));
    }

    #[test]
    fn alarms_go_and_the_event_stays_as_it_was() {
        let event = |alarms: &str| {
            format!("BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nSUMMARY:Long\r\n  line\r\n{alarms}END:VEVENT\r\nEND:VCALENDAR")
        };
        let alarm = "BEGIN:VALARM\r\nTRIGGER:-PT15M\r\nDESCRIPTION:Folded\r\n text\r\nEND:VALARM\r\n";
        let data = event(&alarm.repeat(2));
        assert!(is_calendar(data.as_bytes()));
        assert_eq!(without_alarms(data.as_bytes()), event("").into_bytes());
        assert!(!is_calendar(b"<html>Sign in</html>"));
    }

    #[test]
    fn extensions_become_lowercase_without_replacing_a_file() -> Result<()> {
        let scratch = Scratch::new();
        for path in ["IMG_1.JPG", "Two.Tar.GZ", "plain.txt", "README"] {
            let path = scratch.file(path, path);
            if wants_lowercase(&path) {
                lowercase(&path)?;
            }
        }
        assert_eq!(scratch.list(), ["IMG_1.jpg", "README", "Two.Tar.gz", "plain.txt"]);
        assert_eq!(fs::read_to_string(scratch.0.join("IMG_1.jpg"))?, "IMG_1.JPG");
        assert!(!wants_lowercase(&scratch.folder("Album.JPG")));
        assert!(!wants_lowercase(&scratch.file("a.JPG.crdownload", "")));
        Ok(())
    }

    #[test]
    fn a_renamed_old_file_is_still_known() -> Result<()> {
        let scratch = Scratch::new();
        let old = scratch.file("old.ICS", "");
        let known = known_files(std::slice::from_ref(&scratch.0));
        lowercase(&old)?;
        assert!(is_known(&known, &scratch.0.join("old.ics")));
        assert!(!is_known(&known, &scratch.file("new.ics", "")));
        assert!(is_known(&known, &scratch.0.join("missing.ics")));
        Ok(())
    }
}
