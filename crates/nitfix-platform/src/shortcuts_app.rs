//! Lists and runs the user's shortcuts from the Shortcuts app.

use crate::process;
use anyhow::Result;
use std::time::Duration;

const TOOL: &str = "/usr/bin/shortcuts";
/// A shortcut may wait for the user, so only a forgotten one hits this.
const LONGEST: Duration = Duration::from_secs(60 * 60);

/// Names of all shortcuts. Takes up to a few seconds, so call it from a worker thread.
pub fn list() -> Result<Vec<String>> {
    let text = process::run(TOOL, &["list"], Duration::from_secs(20))?;
    Ok(text.lines().map(str::trim).filter(|line| !line.is_empty()).map(str::to_owned).collect())
}

/// Blocks until the shortcut ends.
pub fn run(name: &str) -> Result<()> {
    process::run(TOOL, &["run", "--", name], LONGEST).map(drop)
}
