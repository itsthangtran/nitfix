use crate::{
    plist::{self, BUNDLE_ID},
    process::{Workspace, cargo, run},
    sign::{self, AD_HOC},
};
use anyhow::{Context, Result, bail, ensure};
use nitfix_core::CATALOG;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

/// What macOS needs to find the extensions. Shortcuts lists actions from Metadata.appintents.
const REQUIRED: [&str; 6] = [
    "PlugIns/NitfixFinder.appex/Contents/Info.plist",
    "PlugIns/NitfixFinder.appex/Contents/MacOS/NitfixFinder",
    "Extensions/NitfixIntents.appex/Contents/Info.plist",
    "Extensions/NitfixIntents.appex/Contents/MacOS/NitfixIntents",
    "Extensions/NitfixIntents.appex/Contents/Resources/Metadata.appintents",
    "Extensions/NitfixIntents.appex/Contents/Resources/actions.json",
];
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
                "--sign" => {
                    options.identity =
                        Some((*args.next().context("--sign needs an identity")?).to_owned())
                }
                other => bail!("unknown bundle option {other}"),
            }
        }
        Ok(options)
    }
}

pub fn bundle(workspace: &Workspace, options: &Options) -> Result<PathBuf> {
    let version = workspace.version()?;
    let mut build = cargo(workspace);
    build.args(["build", "-p", "nitfix-app", "--bins"]);
    if options.release {
        build.arg("--release");
    }
    run(&mut build)?;
    let extensions = build_extensions(workspace, version)?;

    let app = workspace.build().join("Nitfix.app");
    let contents = app.join("Contents");
    if app.exists() {
        fs::remove_dir_all(&app)?;
    }
    for folder in ["MacOS", "PlugIns", "Extensions", "Helpers", "Resources"] {
        fs::create_dir_all(contents.join(folder))?;
    }
    let binaries = workspace
        .target
        .join(if options.release { "release" } else { "debug" });
    for name in ["nitfix", "nitfixctl"] {
        copy(&binaries.join(name), &contents.join("MacOS").join(name))?;
    }
    copy(
        &extensions.join("nitfix-ai"),
        &contents.join("Helpers/nitfix-ai"),
    )?;
    for (name, folder) in [
        ("NitfixFinder.appex", "PlugIns"),
        ("NitfixIntents.appex", "Extensions"),
    ] {
        copy(&extensions.join(name), &contents.join(folder).join(name))?;
    }
    let assets = workspace.root.join("assets");
    for name in [
        "AppIcon.icns",
        "MenuBarTemplate.png",
        "MenuBarTemplate@2x.png",
    ] {
        copy(&assets.join(name), &contents.join("Resources").join(name))?;
    }
    plist::write(
        &plist::app_info(version, CATALOG),
        &contents.join("Info.plist"),
    )?;
    for path in REQUIRED {
        ensure!(
            contents.join(path).exists(),
            "the bundle is missing Contents/{path}"
        );
    }

    let identity = match &options.identity {
        Some(identity) => identity.clone(),
        None => sign::identity("Apple Development")?.unwrap_or_else(|| AD_HOC.to_owned()),
    };
    sign_all(&workspace.root.join("apple"), &app, &identity)?;
    // `codesign --deep` skips Contents/Extensions.
    sign::verify(&contents.join("Extensions/NitfixIntents.appex"))?;
    sign::verify(&app)?;
    Ok(app)
}

fn build_extensions(workspace: &Workspace, version: &str) -> Result<PathBuf> {
    let build = workspace.build();
    let generated = build.join("generated");
    fs::create_dir_all(&generated)?;
    fs::write(
        generated.join("actions.json"),
        plist::actions(CATALOG).to_string(),
    )?;

    run(Command::new("xcodegen")
        .args(["generate", "--quiet", "--spec"])
        .arg(workspace.root.join("apple/project.yml"))
        .arg("--project")
        .arg(&build))
    .context("XcodeGen is required: brew install xcodegen")?;
    let derived = build.join("xcode");
    run(Command::new("xcodebuild")
        .args(["-quiet", "-scheme", "Nitfix", "-configuration", "Release"])
        .args(["-destination", "generic/platform=macOS", "-project"])
        .arg(build.join("NitfixExtensions.xcodeproj"))
        .arg("-derivedDataPath")
        .arg(&derived)
        .arg(format!("MARKETING_VERSION={version}"))
        .arg(format!("CURRENT_PROJECT_VERSION={version}"))
        .arg("build"))?;
    Ok(derived.join("Build/Products/Release"))
}

fn copy(from: &Path, to: &Path) -> Result<()> {
    run(Command::new("ditto")
        .args(["--norsrc", "--noextattr"])
        .arg(from)
        .arg(to))
}

/// Nested code first: signing the app seals the signatures inside it.
fn sign_all(apple: &Path, app: &Path, identity: &str) -> Result<()> {
    let contents = app.join("Contents");
    let parts = [
        ("Helpers/nitfix-ai", "ai", None),
        ("MacOS/nitfixctl", "ctl", None),
        (
            "PlugIns/NitfixFinder.appex",
            "finder",
            Some("Finder/NitfixFinder.entitlements"),
        ),
        (
            "Extensions/NitfixIntents.appex",
            "intents",
            Some("Intents/NitfixIntents.entitlements"),
        ),
    ];
    for (path, id, entitlements) in parts {
        let entitlements = entitlements.map(|path| apple.join(path));
        sign::sign(
            &contents.join(path),
            identity,
            &format!("{BUNDLE_ID}.{id}"),
            entitlements.as_deref(),
        )?;
    }
    sign::sign(
        app,
        identity,
        BUNDLE_ID,
        Some(&apple.join("App/Nitfix.entitlements")),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bundle_options() {
        let expected = Options {
            release: true,
            identity: Some("-".into()),
        };
        assert_eq!(
            Options::parse(&["--sign", "-", "--release"]).expect("options"),
            expected
        );
        assert!(Options::parse(&["--sign"]).is_err());
        assert!(Options::parse(&["--relase"]).is_err());
    }
}
