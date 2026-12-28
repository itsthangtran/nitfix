//! Rust and Swift describe the same JSON by hand. This passes samples both ways through the real types.

use crate::process::{Workspace, capture, cargo, run};
use anyhow::{Context, Result, ensure};
use std::{
    env,
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};

/// Everything the check needs of the app. The other files need AppKit.
const SOURCES: [&str; 3] = ["apple/UI/Model.swift", "apple/UI/Event.swift", "apple/Check/main.swift"];

pub fn check(workspace: &Workspace) -> Result<()> {
    let swift = compile(workspace)?;
    let models = capture(&mut rust(workspace, "models"))?;
    feed(Command::new(&swift).arg("models"), &models, "Swift does not understand the model of Rust")?;
    let events = capture(Command::new(&swift).arg("events"))?;
    feed(&mut rust(workspace, "events"), &events, "Rust does not understand the events of Swift")?;
    println!("Rust and Swift agree on the model and {} sample events", events.lines().count());
    Ok(())
}

/// Uses the SDK and the target of `crates/nitfix-platform/build.rs`.
fn compile(workspace: &Workspace) -> Result<PathBuf> {
    let sdk = capture(Command::new("xcrun").args(["--sdk", "macosx", "--show-sdk-path"]))?;
    let version = env::var("MACOSX_DEPLOYMENT_TARGET").context("run this as cargo xtask contract")?;
    let program = workspace.target.join("contract-check");
    run(Command::new("xcrun")
        .args(["swiftc", "-swift-version", "6", "-warnings-as-errors", "-module-name", "NitfixCheck"])
        .args(["-target", &format!("arm64-apple-macosx{version}"), "-sdk", sdk.trim(), "-o"])
        .arg(&program)
        .args(SOURCES.map(|source| workspace.root.join(source))))?;
    Ok(program)
}

fn rust(workspace: &Workspace, mode: &str) -> Command {
    let mut command = cargo(workspace);
    command.args(["run", "-q", "-p", "nitfix-app", "--example", "contract", "--", mode]);
    command
}

/// The command prints what is wrong. `failure` says what that means.
fn feed(command: &mut Command, input: &str, failure: &str) -> Result<()> {
    let mut child = command.stdin(Stdio::piped()).spawn().context(failure.to_owned())?;
    let sent = child.stdin.take().context("no standard input")?.write_all(input.as_bytes());
    ensure!(child.wait()?.success(), "{failure}");
    sent.context("send the samples")
}
