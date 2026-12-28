mod boundaries;
mod bundle;
mod contract;
mod coverage;
mod dist;
mod plist;
mod process;
mod sign;
mod status;

use anyhow::{Result, bail, ensure};
use process::{Workspace, capture, cargo, run};
use std::process::Command;

const USAGE: &str = "cargo xtask <command>

  bundle [--release] [--sign <identity>]  Build build/Nitfix.app, with nitfixctl unless --release
  dist                                    Zip a release signed with the release key into build/dist
  publish                                 Upload that zip as a draft release of the pushed tag
  notarize                                Zip a Developer ID signed, notarized release into build/dist
  check                                   Format, lint, test, contract and boundary checks
  boundaries                              Check which crates may touch Apple APIs
  contract                                Check that Rust and Swift agree on the model and the events
  coverage                                Check that every catalog row has one feature and a current status
  status                                  Rewrite docs/features.md";

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let workspace = Workspace::load()?;
    match args.as_slice() {
        ["bundle", options @ ..] => {
            let app = bundle::bundle(&workspace, &bundle::Options::parse(options)?)?;
            println!("{}", app.display());
            Ok(())
        }
        ["dist"] => dist::dist(&workspace),
        ["publish"] => dist::publish(&workspace),
        ["notarize"] => dist::notarize(&workspace),
        ["check"] => check(&workspace),
        ["boundaries"] => boundaries::check(&workspace),
        ["contract"] => contract::check(&workspace),
        ["coverage"] => coverage::check(&workspace),
        ["status"] => status::write(&workspace),
        _ => bail!("{USAGE}"),
    }
}

fn check(workspace: &Workspace) -> Result<()> {
    run(cargo(workspace).args(["fmt", "--all", "--check"]))?;
    run(cargo(workspace).args([
        "clippy",
        "--workspace",
        "--all-targets",
        "--features",
        "nitfix-app/control",
        "--",
        "-D",
        "warnings",
    ]))?;
    run(cargo(workspace).args(["test", "--workspace"]))?;
    contract::check(workspace)?;
    no_captures(workspace)?;
    boundaries::check(workspace)
}

/// Screenshots and logs from the VMs can show anything that was on screen, and this repository is public.
fn no_captures(workspace: &Workspace) -> Result<()> {
    let tracked = capture(Command::new("git").arg("-C").arg(&workspace.root).args(["ls-files", "verification/runs"]))?;
    ensure!(
        tracked.is_empty(),
        "raw captures are tracked by Git; run git rm -r --cached verification/runs:\n{tracked}"
    );
    Ok(())
}
