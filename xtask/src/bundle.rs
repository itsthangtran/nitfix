use crate::{
    plist::{self, BUNDLE_ID},
    process::{Workspace, cargo, run},
    sign::{self, AD_HOC},
};
use anyhow::{Context, Result, bail};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Debug, Default, PartialEq)]
pub struct Options {
    pub release: bool,
    /// `None` picks an Apple Development identity, or ad-hoc when there is none.
    pub identity: Option<String>,
}

impl Options {
    pub fn parse(args: &[&str]) -> Result<Self> {
        let mut options = Self::default();
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            match *arg {
                "--release" => options.release = true,
                "--sign" => options.identity = Some((*args.next().context("--sign needs an identity")?).to_owned()),
                other => bail!("unknown bundle option {other}"),
            }
        }
        Ok(options)
    }
}

/// `nitfixctl` can drive the whole app, so a release neither has it nor accepts it.
fn executables(release: bool) -> &'static [&'static str] {
    if release { &["nitfix"] } else { &["nitfix", "nitfixctl"] }
}

pub fn bundle(workspace: &Workspace, options: &Options) -> Result<PathBuf> {
    let version = workspace.version()?;
    let mut build = cargo(workspace);
    build.args(["build", "-p", "nitfix-app", "--bins"]);
    if options.release {
        build.arg("--release");
    } else {
        build.args(["--features", "control"]);
    }
    run(&mut build)?;

    let app = workspace.build().join("Nitfix.app");
    let contents = app.join("Contents");
    if app.exists() {
        fs::remove_dir_all(&app)?;
    }
    for folder in ["MacOS", "Resources"] {
        fs::create_dir_all(contents.join(folder))?;
    }
    let binaries = workspace.target.join(if options.release { "release" } else { "debug" });
    for name in executables(options.release) {
        copy(&binaries.join(name), &contents.join("MacOS").join(name))?;
    }
    let assets = workspace.root.join("assets");
    for name in ["AppIcon.icns", "MenuBarTemplate.png", "MenuBarTemplate@2x.png"] {
        copy(&assets.join(name), &contents.join("Resources").join(name))?;
    }
    plist::write(&plist::app_info(version), &contents.join("Info.plist"))?;

    if options.identity.as_deref() == Some(sign::RELEASE) {
        sign::unlock_release()?;
    }
    let identity = match &options.identity {
        Some(identity) => identity.clone(),
        None => sign::identity("Apple Development")?.unwrap_or_else(|| AD_HOC.to_owned()),
    };
    sign_all(&workspace.root.join("apple"), &app, &identity, options.release)?;
    sign::verify(&app)?;
    Ok(app)
}

fn copy(from: &Path, to: &Path) -> Result<()> {
    run(Command::new("ditto").args(["--norsrc", "--noextattr"]).arg(from).arg(to))
}

/// Nested code first: signing the app seals the signatures inside it.
fn sign_all(apple: &Path, app: &Path, identity: &str, release: bool) -> Result<()> {
    if !release {
        sign::sign(&app.join("Contents/MacOS/nitfixctl"), identity, &format!("{BUNDLE_ID}.ctl"), None)?;
    }
    sign::sign(app, identity, BUNDLE_ID, Some(&apple.join("App/Nitfix.entitlements")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_release_has_no_control_tool() {
        assert_eq!(executables(true), ["nitfix"]);
    }

    #[test]
    fn parses_bundle_options() {
        let expected = Options { release: true, identity: Some("-".into()) };
        assert_eq!(Options::parse(&["--sign", "-", "--release"]).expect("options"), expected);
        assert!(Options::parse(&["--sign"]).is_err());
        assert!(Options::parse(&["--relase"]).is_err());
    }
}
