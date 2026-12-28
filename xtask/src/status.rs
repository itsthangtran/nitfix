//! `docs/features.md`, written from the catalog and the recorded evidence.

use crate::process::{Workspace, capture};
use anyhow::{Context, Result, bail, ensure};
use nitfix_core::{CATALOG, Descriptor, Lane};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt::Write as _, fs, io::ErrorKind, path::Path, process::Command};

pub const TABLE: &str = "docs/features.md";
const EVIDENCE: &str = "verification/evidence";
/// What the app is made of.
const SOURCES: [&str; 9] = [
    "crates",
    "apple",
    "catalog",
    "assets",
    "Cargo.toml",
    "Cargo.lock",
    "xtask/src/bundle.rs",
    "xtask/src/plist.rs",
    "xtask/src/sign.rs",
];
/// A new version number of Nitfix alone does not make evidence old. One of a dependency comes with a new checksum.
const VERSION_LINE: &str = "-I^version = ";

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

/// Fails when the app changed after a feature was watched working. Only a release asks, because evidence is
/// always behind while someone works on the app.
pub fn require_fresh(workspace: &Workspace) -> Result<()> {
    let mut commits: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (slug, evidence) in evidence(&workspace.root.join(EVIDENCE))? {
        commits.entry(evidence.commit).or_default().push(slug);
    }
    let mut problems = Vec::new();
    for (commit, slugs) in commits {
        let changed = changed_since(&workspace.root, &commit)?;
        if let Some(first) = changed.first() {
            let more = if changed.len() > 1 { format!(" and {} more", changed.len() - 1) } else { String::new() };
            problems.push(format!("{first}{more} changed after the evidence for {}", slugs.join(", ")));
        }
    }
    ensure!(problems.is_empty(), "{}\nverify these features again, see the verify-nitfix skill", problems.join("\n"));
    Ok(())
}

/// Sources that differ from `commit`, also ones that are not committed.
fn changed_since(root: &Path, commit: &str) -> Result<Vec<String>> {
    let git = |arguments: &[&str]| {
        capture(Command::new("git").arg("-C").arg(root).args(arguments).arg("--").args(SOURCES))
            .with_context(|| format!("compare the app with commit {commit} of the evidence"))
    };
    let changed = git(&["diff", "--name-only", VERSION_LINE, "--end-of-options", commit])?;
    let new = git(&["ls-files", "--others", "--exclude-standard"])?;
    Ok(changed.lines().chain(new.lines()).map(str::to_owned).collect())
}

/// Slugs with complete evidence.
fn verified(folder: &Path) -> Result<BTreeMap<String, Place>> {
    Ok(evidence(folder)?.into_iter().map(|(slug, evidence)| (slug, evidence.place)).collect())
}

/// Broken or stray evidence is an error, not a missing row.
fn evidence(folder: &Path) -> Result<BTreeMap<String, Evidence>> {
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
        let evidence =
            check_evidence(&fs::read_to_string(&path)?).with_context(|| format!("read {}", path.display()))?;
        ensure!(
            entry.lane != Lane::Hardware || evidence.place != Place::Vm,
            "{} needs a device, so its env is hardware or simulated",
            path.display()
        );
        slugs.insert(slug.to_owned(), evidence);
    }
    Ok(slugs)
}

fn check_evidence(text: &str) -> Result<Evidence> {
    let evidence: Evidence = serde_json::from_str(text)?;
    ensure!(
        evidence.commit.len() == 40 && evidence.commit.bytes().all(|byte| byte.is_ascii_hexdigit()),
        "commit is not a full commit hash"
    );
    ensure!(!evidence.macos.is_empty(), "macos is empty");
    ensure!(!evidence.steps.is_empty(), "steps is empty");
    ensure!(!evidence.observed.is_empty(), "observed is empty");
    Ok(evidence)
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

    const COMPLETE: &str = r#"{"commit":"8ff852ec927028d9318a693c6e13b96db40ccd50","macos":"27.3","env":"vm","steps":["press"],"observed":"moved","artifacts":[]}"#;

    #[test]
    fn evidence_must_be_complete() {
        assert!(check_evidence(COMPLETE).is_ok());
        assert!(check_evidence(&COMPLETE.replace(r#","artifacts":[]"#, "")).is_err());
        assert!(check_evidence(&COMPLETE.replace("moved", "")).is_err());
        assert!(check_evidence(&COMPLETE.replace("8ff852ec927028d9318a693c6e13b96db40ccd50", "HEAD")).is_err());
        assert!(check_evidence(&COMPLETE.replace(r#""vm""#, r#""laptop""#)).is_err());
    }

    #[test]
    fn evidence_is_old_once_the_app_changed() -> Result<()> {
        let root = std::env::temp_dir().join(format!("nitfix-evidence-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("crates"))?;
        let git = |arguments: &[&str]| {
            let identity = ["-c", "user.name=test", "-c", "user.email=test@localhost", "-c", "commit.gpgsign=false"];
            capture(Command::new("git").arg("-C").arg(&root).args(identity).args(arguments))
        };
        git(&["init", "--quiet"])?;
        let lock = |own: &str, checksum: &str| {
            let text =
                format!("name = \"nitfix\"\nversion = \"{own}\"\n\nname = \"serde\"\nchecksum = \"{checksum}\"\n");
            fs::write(root.join("Cargo.lock"), text)
        };
        fs::create_dir_all(root.join("xtask/src"))?;
        fs::write(root.join("crates/a.rs"), "one")?;
        fs::write(root.join("xtask/src/plist.rs"), "one")?;
        fs::write(root.join("xtask/src/main.rs"), "one")?;
        lock("0.5.1", "aa")?;
        git(&["add", "."])?;
        git(&["commit", "--quiet", "-m", "first"])?;
        let commit = git(&["rev-parse", "HEAD"])?.trim().to_owned();

        lock("0.5.2", "aa")?;
        fs::write(root.join("xtask/src/main.rs"), "two")?;
        assert!(changed_since(&root, &commit)?.is_empty(), "neither a new version nor a tool is a new app");
        lock("0.5.2", "bb")?;
        fs::write(root.join("xtask/src/plist.rs"), "two")?;
        assert_eq!(changed_since(&root, &commit)?, ["Cargo.lock", "xtask/src/plist.rs"]);
        lock("0.5.2", "aa")?;
        fs::write(root.join("xtask/src/plist.rs"), "one")?;
        fs::write(root.join("crates/a.rs"), "two")?;
        assert_eq!(changed_since(&root, &commit)?, ["crates/a.rs"]);
        git(&["commit", "--quiet", "-am", "second"])?;
        assert_eq!(changed_since(&root, &commit)?, ["crates/a.rs"]);
        fs::write(root.join("crates/b.rs"), "new")?;
        assert_eq!(changed_since(&root, &commit)?, ["crates/a.rs", "crates/b.rs"]);
        assert!(changed_since(&root, "0000000000000000000000000000000000000000").is_err(), "an unknown commit");
        fs::remove_dir_all(&root)?;
        Ok(())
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
