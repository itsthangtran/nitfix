//! `docs/features.md`, written from the catalog and the recorded evidence.

use crate::process::Workspace;
use anyhow::{Context, Result, bail, ensure};
use nitfix_core::{CATALOG, Descriptor, Lane};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt::Write as _, fs, io::ErrorKind, path::Path};

pub const TABLE: &str = "docs/features.md";
const EVIDENCE: &str = "verification/evidence";

/// Underscored fields are read only so that a file without them is rejected.
#[derive(Deserialize)]
struct Evidence {
    commit: String,
    macos: String,
    #[serde(rename = "env")]
    place: Place,
    steps: Vec<String>,
    observed: String,
    #[serde(rename = "artifacts")]
    _artifacts: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Place {
    Vm,
    Hardware,
    /// The running app reacted to a stand-in for a device, which the first step names.
    Simulated,
}

pub fn write(workspace: &Workspace) -> Result<()> {
    let text = table(CATALOG, &verified(&workspace.root.join(EVIDENCE))?);
    let path = workspace.root.join(TABLE);
    fs::create_dir_all(path.parent().context("table has no folder")?)?;
    fs::write(path, text)?;
    println!("wrote {TABLE}");
    Ok(())
}

pub fn is_current(workspace: &Workspace) -> Result<bool> {
    let expected = table(CATALOG, &verified(&workspace.root.join(EVIDENCE))?);
    match fs::read_to_string(workspace.root.join(TABLE)) {
        Ok(text) => Ok(text == expected),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}

/// Slugs with complete evidence. Broken or stray evidence is an error, not a missing row.
fn verified(folder: &Path) -> Result<BTreeMap<String, Place>> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(error) => return Err(error.into()),
    };
    let mut slugs = BTreeMap::new();
    for entry in entries {
        let path = entry?.path();
        let name = path.file_name().and_then(|name| name.to_str());
        let Some(slug) = name.and_then(|name| name.strip_suffix(".json")) else {
            continue;
        };
        let Some(entry) = CATALOG.iter().find(|entry| entry.slug == slug) else {
            bail!("{} is not named after a catalog feature", path.display());
        };
        let place = check_evidence(&fs::read_to_string(&path)?).with_context(|| format!("read {}", path.display()))?;
        ensure!(
            entry.lane != Lane::Hardware || place != Place::Vm,
            "{} needs a device, so its env is hardware or simulated",
            path.display()
        );
        slugs.insert(slug.to_owned(), place);
    }
    Ok(slugs)
}

fn check_evidence(text: &str) -> Result<Place> {
    let evidence: Evidence = serde_json::from_str(text)?;
    ensure!(!evidence.commit.is_empty(), "commit is empty");
    ensure!(!evidence.macos.is_empty(), "macos is empty");
    ensure!(!evidence.steps.is_empty(), "steps is empty");
    ensure!(!evidence.observed.is_empty(), "observed is empty");
    Ok(evidence.place)
}

fn table(catalog: &[Descriptor], verified: &BTreeMap<String, Place>) -> String {
    let simulated = verified.values().filter(|place| **place == Place::Simulated).count();
    let mut text = format!(
        "# Features\n\nWritten by `cargo xtask status`. Verified means the feature was watched working in the running app and the evidence was recorded. Simulated means the same, but a stand-in took the place of a device, such as a posted key for a real one.\n\n{} of {} verified, {simulated} of them simulated.\n\n| Feature | What it does | Group | Kind | Status |\n| --- | --- | --- | --- | --- |\n",
        verified.len(),
        catalog.len()
    );
    for entry in catalog {
        let status = match verified.get(entry.slug) {
            Some(Place::Simulated) => format!("[Verified, simulated](../{EVIDENCE}/{}.json)", entry.slug),
            Some(Place::Vm | Place::Hardware) => format!("[Verified](../{EVIDENCE}/{}.json)", entry.slug),
            None => "Not verified".to_owned(),
        };
        let (title, detail) = (cell(entry.title), cell(entry.detail));
        let _ = writeln!(text, "| {title} | {detail} | {} | {} | {status} |", name(entry.group), name(entry.kind));
    }
    text
}

fn cell(text: &str) -> String {
    text.replace('|', "\\|")
}

/// The catalog spelling of a unit variant.
fn name(value: impl Serialize) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(name)) => name.replace('-', " "),
        other => unreachable!("catalog enums serialize to strings, got {other:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMPLETE: &str =
        r#"{"commit":"abc","macos":"27.3","env":"vm","steps":["press"],"observed":"moved","artifacts":[]}"#;

    #[test]
    fn evidence_must_be_complete() {
        assert!(check_evidence(COMPLETE).is_ok());
        assert!(check_evidence(&COMPLETE.replace(r#","artifacts":[]"#, "")).is_err());
        assert!(check_evidence(&COMPLETE.replace("moved", "")).is_err());
        assert!(check_evidence(&COMPLETE.replace(r#""vm""#, r#""laptop""#)).is_err());
    }

    #[test]
    fn only_features_with_evidence_are_verified() {
        let (slug, other) = (CATALOG[0].slug, CATALOG[1].slug);
        let places = [(slug.to_owned(), Place::Vm), (other.to_owned(), Place::Simulated)];
        let text = table(CATALOG, &BTreeMap::from(places));
        assert_eq!(text.matches("[Verified]").count(), 1);
        assert_eq!(text.matches("[Verified, simulated]").count(), 1);
        assert_eq!(text.matches("| Not verified |").count(), CATALOG.len() - 2);
        assert!(text.contains(&format!("evidence/{slug}.json")));
        assert!(text.contains("2 of ") && text.contains("1 of them simulated"));
    }
}
