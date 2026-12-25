//! Lists and runs the user's shortcuts from the Shortcuts app.

use crate::process::{self, Finished, ScriptError};
use anyhow::{Result, bail};
use std::time::Duration;

const TOOL: &str = "/usr/bin/shortcuts";
/// A shortcut may wait for the user, so only a forgotten one hits this.
const LONGEST: Duration = Duration::from_secs(60 * 60);

/// Names of all shortcuts. Takes up to a few seconds, so call it from a worker thread.
pub fn list() -> Result<Vec<String>> {
    let text = process::run(TOOL, &["list"], Duration::from_secs(20))?;
    Ok(text.lines().map(str::trim).filter(|line| !line.is_empty()).map(str::to_owned).collect())
}

/// Blocks until the shortcut ends. A person who cancels it gets [`ScriptError::Cancelled`], which
/// alerts leave out.
pub fn run(name: &str) -> Result<()> {
    outcome(&process::output(TOOL, &["run", "--", name], LONGEST)?)
}

fn outcome(done: &Finished) -> Result<()> {
    // The tool says this in English on every Mac. Only the whole message counts, since the error
    // of an action can hold the same words.
    const CANCELLED: &str = "Error: Running was cancelled";
    match done.code {
        Some(0) => Ok(()),
        Some(_) if done.stderr == CANCELLED => Err(ScriptError::Cancelled.into()),
        _ if done.stderr.is_empty() => bail!("The shortcut stopped (exit code {:?})", done.code),
        _ => bail!("{}", done.stderr.strip_prefix("Error: ").unwrap_or(&done.stderr)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cancelled(code: Option<i32>, stderr: &str) -> bool {
        let done = Finished { code, stdout: Vec::new(), stderr: stderr.into() };
        outcome(&done).is_err_and(|error| error.downcast_ref() == Some(&ScriptError::Cancelled))
    }

    #[test]
    fn only_a_cancel_by_the_person_counts_as_cancelled() {
        assert!(cancelled(Some(1), "Error: Running was cancelled"));
        assert!(!cancelled(Some(1), "Error: The operation couldn’t be completed. Couldn’t find shortcut"));
        assert!(!cancelled(Some(1), "Error: The script said: Running was cancelled"));
        assert!(!cancelled(Some(1), ""));
        assert!(!cancelled(None, ""));
    }

    #[test]
    fn real_errors_keep_their_reason_and_success_ignores_warnings() {
        let done = |code, stderr: &str| Finished { code: Some(code), stdout: Vec::new(), stderr: stderr.into() };
        let error = outcome(&done(1, "Error: Couldn’t find shortcut")).unwrap_err();
        assert_eq!(error.to_string(), "Couldn’t find shortcut");
        assert!(outcome(&done(0, "a warning")).is_ok());
    }
}
