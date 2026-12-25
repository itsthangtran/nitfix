//! Rename with AI and Restore Original Name.

use crate::{
    files, kinds,
    tool::{Form, Spec, Task, extension, made, name, text},
};
use anyhow::{Context, Result, bail};
use nitfix_core::Output;
use nitfix_platform::{
    ai::{self, NameStyle},
    file_meta,
};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

pub const RENAME: Spec = Spec::new(rename_run)
    .menu(|look| look.entry_if(look.all(|fact| fact.form == Form::File && can_describe(&fact.extension)), "sparkles"));
pub const RESTORE: Spec = Spec::new(|task: &Task| -> Result<Output> { files::each(task.items()?, restore).map(made) })
    .menu(|look| {
        look.entry_if(
            look.facts.iter().any(|fact| ai::original_name(&fact.path).is_some()),
            "arrow.uturn.backward.circle",
        )
    });

/// APFS allows 255 UTF-8 bytes in a name.
const NAME_LIMIT: usize = 255;
/// Leaves room for the number of a taken name.
const NUMBER_ROOM: usize = 5;

fn can_describe(extension: &str) -> bool {
    kinds::is_image(extension) || extension == "pdf"
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DatePlace {
    None,
    Start,
    End,
}

fn date_place(naming: &Value) -> DatePlace {
    match text(naming, "date") {
        Some("start") => DatePlace::Start,
        Some("end") => DatePlace::End,
        _ => DatePlace::None,
    }
}

/// Joins name, date and extension, shortening only the name.
fn compose(name: &str, day: &str, place: DatePlace, style: NameStyle, extension: &str) -> String {
    let gap = if style == NameStyle::Kebab { "-" } else { " " };
    let clean: String = name.chars().map(|c| if matches!(c, '/' | ':' | '\0') { '-' } else { c }).collect();
    let dot = if extension.is_empty() { "" } else { "." };
    let date = if place == DatePlace::None { 0 } else { day.len() + gap.len() };
    let room = NAME_LIMIT.saturating_sub(NUMBER_ROOM + date + dot.len() + extension.len());
    let mut end = clean.len().min(room);
    while !clean.is_char_boundary(end) {
        end -= 1;
    }
    let short = clean[..end].trim().trim_start_matches('.');
    match place {
        DatePlace::None => format!("{short}{dot}{extension}"),
        DatePlace::Start => format!("{day}{gap}{short}{dot}{extension}"),
        DatePlace::End => format!("{short}{gap}{day}{dot}{extension}"),
    }
}

fn rename_run(task: &Task) -> Result<Output> {
    let style = NameStyle::parse(text(&task.naming, "style").unwrap_or_default());
    let place = date_place(&task.naming);
    files::each(task.items()?, |path| {
        if !can_describe(&extension(path)) || !path.is_file() {
            bail!("only images and PDFs can be renamed");
        }
        let described = ai::describe_image(path, style)?;
        let created = fs::metadata(path)?.created().unwrap_or_else(|_| SystemTime::now());
        let kept = path.extension().unwrap_or_default().to_string_lossy();
        let new = compose(&described.name, &file_meta::stamp(created, "yyyy-MM-dd"), place, style, &kept);
        rename(path, &new, &described.description)
    })
    .map(made)
}

fn rename(path: &Path, new: &str, description: &str) -> Result<PathBuf> {
    let folder = path.parent().context("The file has no folder")?;
    let fresh = ai::original_name(path).is_none();
    ai::remember_name(path)?;
    match files::move_as(path, folder, new) {
        Ok(renamed) => {
            if !description.is_empty() {
                file_meta::set_spotlight_text(&renamed, "kMDItemDescription", description)?;
            }
            Ok(renamed)
        }
        Err(error) => {
            if fresh {
                ai::forget_name(path)?;
            }
            Err(error)
        }
    }
}

fn restore(path: &Path) -> Result<PathBuf> {
    let original = ai::original_name(path).with_context(|| format!("{} was not renamed with AI", name(path)))?;
    let restored = files::move_as(path, path.parent().context("The file has no folder")?, &original)?;
    ai::forget_name(&restored)?;
    Ok(restored)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::tests::Scratch;

    #[test]
    fn names_follow_style_and_date_and_fit_the_disk() {
        let day = "2026-07-28";
        assert_eq!(compose("Kyoto hotel", day, DatePlace::None, NameStyle::Sentence, "png"), "Kyoto hotel.png");
        assert_eq!(
            compose("kyoto-hotel", day, DatePlace::Start, NameStyle::Kebab, "png"),
            "2026-07-28-kyoto-hotel.png"
        );
        assert_eq!(compose("Kyoto Hotel", day, DatePlace::End, NameStyle::Title, ""), "Kyoto Hotel 2026-07-28");
        assert_eq!(compose("../a:b", day, DatePlace::None, NameStyle::Sentence, "png"), "-a-b.png");
        let long = compose(&"旅".repeat(200), day, DatePlace::End, NameStyle::Sentence, "jpeg");
        assert!(long.len() <= NAME_LIMIT - NUMBER_ROOM && long.ends_with(" 2026-07-28.jpeg"));
    }

    #[test]
    fn restoring_brings_back_the_first_name_even_when_it_is_taken() -> Result<()> {
        let scratch = Scratch::new();
        let shot = scratch.file("Screenshot.png", "shot");
        let first = rename(&shot, "Kyoto.png", "A hotel.")?;
        let second = rename(&first, "Osaka.png", "")?;
        assert_eq!(restore(&second)?, scratch.0.join("Screenshot.png"));
        assert!(restore(&shot).is_err());
        let again = rename(&shot, "Kyoto.png", "")?;
        scratch.file("Screenshot.png", "newer");
        assert_eq!(restore(&again)?, scratch.0.join("Screenshot 2.png"));
        assert_eq!(fs::read_to_string(&shot)?, "newer");
        Ok(())
    }
}
