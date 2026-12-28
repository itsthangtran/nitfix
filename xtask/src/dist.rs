use crate::{
    bundle::{Options, bundle},
    plist::BUNDLE_ID,
    process::{Workspace, capture, run},
    sign::{self, DEVELOPER_ID, RELEASE},
    status,
};
use anyhow::{Context, Result};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

pub fn dist(workspace: &Workspace) -> Result<()> {
    status::require_fresh(workspace)?;
    let app = bundle(workspace, &Options { release: true, identity: Some(RELEASE.to_owned()) })?;
    sign::verify_release(&app, BUNDLE_ID)?;
    checksum(&archive(workspace, &app)?)
}

pub fn notarize(workspace: &Workspace) -> Result<()> {
    status::require_fresh(workspace)?;
    let variable = |name: &str| env::var(name).with_context(|| format!("{name} is not set"));
    let key = variable("APPLE_API_KEY_PATH")?;
    let key_id = variable("APPLE_API_KEY_ID")?;
    let issuer = variable("APPLE_API_ISSUER")?;
    let identity = sign::identity(DEVELOPER_ID)?.context("no Developer ID Application identity in the keychain")?;

    let app = bundle(workspace, &Options { release: true, identity: Some(identity) })?;
    let upload = archive(workspace, &app)?;
    run(Command::new("xcrun")
        .args(["notarytool", "submit", "--wait", "--key", &key, "--key-id", &key_id, "--issuer", &issuer])
        .arg(&upload))?;
    run(Command::new("xcrun").args(["stapler", "staple"]).arg(&app))?;
    // The ticket is stapled to the app, so the uploaded zip is already out of date.
    checksum(&archive(workspace, &app)?)
}

/// Uploads what `dist` wrote as a draft release of the pushed tag. A person tests the download and publishes it.
pub fn publish(workspace: &Workspace) -> Result<()> {
    let tag = format!("v{}", workspace.version()?);
    let zip = workspace.build().join("dist").join(format!("Nitfix-{}.zip", workspace.version()?));
    run(Command::new("gh")
        .args([
            "release",
            "create",
            &tag,
            "--verify-tag",
            "--draft",
            "--title",
            &format!("Nitfix {tag}"),
            "--notes-file",
        ])
        .arg(workspace.root.join("docs/release-notes.md"))
        .arg(&zip)
        .arg(zip.with_extension("zip.sha256"))
        .current_dir(&workspace.root))
}

fn archive(workspace: &Workspace, app: &Path) -> Result<PathBuf> {
    let folder = workspace.build().join("dist");
    fs::create_dir_all(&folder)?;
    let zip = folder.join(format!("Nitfix-{}.zip", workspace.version()?));
    run(Command::new("ditto").args(["-c", "-k", "--sequesterRsrc", "--keepParent"]).arg(app).arg(&zip))?;
    Ok(zip)
}

fn checksum(zip: &Path) -> Result<()> {
    let folder = zip.parent().context("zip has no folder")?;
    let name = zip.file_name().context("zip has no name")?;
    let line = capture(Command::new("shasum").args(["-a", "256"]).arg(name).current_dir(folder))?;
    fs::write(zip.with_extension("zip.sha256"), &line)?;
    println!("{}\n{}", zip.display(), line.trim_end());
    Ok(())
}
