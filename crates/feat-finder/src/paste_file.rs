//! Command+V in Finder saves a copied image or text as a file. Copied files paste as usual.

use crate::{
    behavior::{KeyFilter, On, Part, Rule, choices, give_back, spec},
    create,
    ctx::{COMMAND, Ctx, Lane},
    naming::{Subject, suggest_name},
    view::{self, Focus},
};
use anyhow::Result;
use nitfix_core::{
    FeatureId, FilterSlot, Host, Signal,
    settings::{Control, OptionSpec},
};
use nitfix_platform::{finder_events as events, log, pasteboard};
use serde_json::Value;
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::Arc,
};

const PLACES: &[Focus] = &[Focus::Files, Focus::Desktop];
/// Best quality first.
const IMAGES: [&str; 6] =
    ["public.png", "public.tiff", "public.heic", "public.jpeg", "com.compuserve.gif", "org.webmproject.webp"];
const FILE_TYPES: [&str; 5] = [
    "public.file-url",
    "NSFilenamesPboardType",
    "com.apple.pasteboard.promised-file-url",
    "com.apple.pasteboard.promised-file-content-type",
    "com.apple.NSFilePromiseItemMetaData",
];

#[derive(Clone, Copy, Debug, PartialEq)]
struct Options {
    jpeg: bool,
    markdown: bool,
    ai_name: bool,
}

impl Options {
    fn read(options: &Value) -> Self {
        let is = |key: &str, value: &str| options.get(key).and_then(Value::as_str) == Some(value);
        Self {
            jpeg: is("image-format", "jpeg"),
            markdown: is("text-format", "markdown"),
            ai_name: options.get("ai-name").and_then(Value::as_bool).unwrap_or(false),
        }
    }
}

#[derive(Debug, PartialEq)]
enum Content {
    /// Files, or nothing this feature can save.
    Native,
    Image(&'static str),
    Text,
}

fn choose(types: &[String], text: Option<&str>) -> Content {
    let has = |wanted: &str| types.iter().any(|kind| kind == wanted);
    if FILE_TYPES.iter().any(|kind| has(kind)) {
        return Content::Native;
    }
    // Spreadsheets and word processors add a picture of copied text, and browsers add the
    // address to a copied picture.
    let words = text.is_some_and(|text| !text.trim().is_empty());
    let address = text.is_some_and(|text| {
        let text = text.trim();
        (text.starts_with("https://") || text.starts_with("http://") || text.starts_with("data:"))
            && !text.contains(char::is_whitespace)
    });
    match IMAGES.iter().find(|kind| has(kind)) {
        Some(kind) if !words || address => Content::Image(kind),
        _ if words => Content::Text,
        _ => Content::Native,
    }
}

/// Gives the saved file its suggested name, unless someone renamed, moved or replaced it.
fn rename(path: &Path, name: &str) -> Result<PathBuf> {
    let (Some(folder), Some(extension)) = (path.parent(), path.extension().and_then(|extension| extension.to_str()))
    else {
        return Ok(path.into());
    };
    for number in 1.. {
        let target = folder.join(create::numbered(name, extension, number));
        match events::rename_exclusive(path, &target) {
            Ok(()) => return Ok(target),
            Err(taken) if taken.kind() == ErrorKind::AlreadyExists => {}
            Err(problem) => return Err(problem.into()),
        }
    }
    unreachable!("the numbers do not run out")
}

fn name_later(path: PathBuf, text: Option<String>) -> Result<()> {
    std::thread::Builder::new().name("nitfix-finder-naming".into()).spawn(move || {
        let subject = text.as_deref().map_or(Subject::Image(&path), Subject::Text);
        let name = match suggest_name(&subject) {
            Ok(Some(name)) => name,
            Ok(None) => return,
            Err(problem) => return log::error(format_args!("no name was suggested: {problem:#}")),
        };
        let was_selected = events::selection().is_ok_and(|found| found == [path.clone()]);
        if (was_selected && view::focus() == Focus::Text) || fs::symlink_metadata(&path).is_err() {
            return;
        }
        match rename(&path, &name) {
            Ok(path) if was_selected => {
                create::show(&path);
            }
            Ok(_) => {}
            Err(problem) => log::error(format_args!("naming the pasted file failed: {problem:#}")),
        }
    })?;
    Ok(())
}

fn save(content: &Content, options: Options) -> Result<(PathBuf, Option<String>)> {
    let folder = events::insertion_folder()?;
    if let Content::Image(kind) = content {
        let data = pasteboard::data(kind).unwrap_or_default();
        let same = *kind == if options.jpeg { "public.jpeg" } else { "public.png" };
        let bytes = if same { data } else { events::encode_image(&data, options.jpeg)? };
        let extension = if options.jpeg { "jpg" } else { "png" };
        return Ok((create::new_file(&folder, "Pasted image", extension, &bytes)?, None));
    }
    let text = pasteboard::text().unwrap_or_default();
    let extension = if options.markdown { "md" } else { "txt" };
    Ok((create::new_file(&folder, "Pasted text", extension, text.as_bytes())?, Some(text)))
}

fn paste(options: Options, key: &Value) -> Result<()> {
    let content = choose(&pasteboard::types(), pasteboard::text().as_deref());
    if content == Content::Native {
        return give_back(key);
    }
    match save(&content, options) {
        Ok((path, text)) => {
            create::show(&path);
            if options.ai_name { name_later(path, text) } else { Ok(()) }
        }
        Err(problem) => {
            events::notice("The clipboard was not saved as a file", &format!("{problem:#}"));
            Err(problem)
        }
    }
}

#[derive(Default)]
pub struct PasteFile {
    lane: Option<Lane>,
}

impl Part for PasteFile {
    fn id(&self) -> FeatureId {
        FeatureId::PasteAsFile
    }

    fn start(&mut self, ctx: &Arc<Ctx>, host: &dyn Host) -> Result<()> {
        self.lane = Some(Lane::new(self.id()));
        let rules = vec![Rule { on: On::Letter('v'), mods: COMMAND, name: "paste", places: PLACES }];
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
            let (options, key) = (Options::read(&host.options(self.id())), data.clone());
            lane.run(move || paste(options, &key));
        }
        Ok(())
    }

    fn specs(&self) -> Vec<OptionSpec> {
        vec![
            spec("image-format", "Image format", choices("png", &[("png", "PNG"), ("jpeg", "JPEG")])),
            spec("text-format", "Text format", choices("text", &[("text", "Plain text"), ("markdown", "Markdown")])),
            spec("ai-name", "Name files with Apple Intelligence", Control::Switch { default: false }),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::create::tests::Scratch;

    fn types(list: &[&str]) -> Vec<String> {
        list.iter().map(|kind| (*kind).to_owned()).collect()
    }

    #[test]
    fn files_always_paste_natively() {
        // Copying a picture file also puts its icon and name on the clipboard.
        let copied = types(&["public.file-url", "public.utf8-plain-text", "public.tiff"]);
        assert_eq!(choose(&copied, Some("photo.png")), Content::Native);
        assert_eq!(choose(&types(&["com.apple.pasteboard.promised-file-url", "public.tiff"]), None), Content::Native);
        assert_eq!(choose(&[], None), Content::Native);
        assert_eq!(choose(&types(&["public.utf8-plain-text"]), Some(" \n")), Content::Native);
    }

    #[test]
    fn images_and_text_are_told_apart() {
        assert_eq!(choose(&types(&["public.tiff", "public.png"]), None), Content::Image("public.png"));
        assert_eq!(
            choose(&types(&["public.tiff", "public.html"]), Some("https://a.example/b.png")),
            Content::Image("public.tiff")
        );
        assert_eq!(choose(&types(&["public.tiff", "public.utf8-plain-text"]), Some("1\t2")), Content::Text);
        assert_eq!(choose(&types(&["public.utf8-plain-text"]), Some("https://a.example")), Content::Text);
    }

    #[test]
    fn a_suggested_name_never_replaces_a_file() {
        let dir = Scratch::new();
        let path = create::new_file(&dir.0, "Pasted text", "txt", b"new").unwrap();
        fs::write(dir.0.join("Plan.txt"), "old").unwrap();
        assert_eq!(rename(&path, "Plan").unwrap(), dir.0.join("Plan 2.txt"));
        assert_eq!(fs::read(dir.0.join("Plan.txt")).unwrap(), b"old");
        assert!(rename(&path, "Plan").is_err());
    }
}
