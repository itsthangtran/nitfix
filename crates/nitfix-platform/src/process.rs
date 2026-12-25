//! Command line tools and AppleScript, always with a time limit.

use anyhow::{Context, Result, bail};
use std::{
    ffi::OsStr,
    fmt,
    io::Read,
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Finished {
    /// `None` when a signal ended it.
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: String,
}

#[derive(Debug, PartialEq)]
pub struct TimedOut;

impl fmt::Display for TimedOut {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("The command took too long")
    }
}

impl std::error::Error for TimedOut {}

/// Runs a tool by absolute path without a shell and reports its exit code. Kills it at `timeout`
/// and returns [`TimedOut`].
pub fn output<S: AsRef<OsStr>>(tool: &str, args: &[S], timeout: Duration) -> Result<Finished> {
    let deadline = Instant::now() + timeout;
    let mut child = Command::new(tool)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("{tool} could not start"))?;
    let stdout = drain(child.stdout.take())?;
    let stderr = drain(child.stderr.take())?;
    let mut pause = Duration::from_millis(1);
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            child.kill()?;
            child.wait()?;
            return Err(TimedOut.into());
        }
        std::thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(20));
    };
    // A background process it left behind can keep the pipes open, so do not wait forever.
    let left = deadline.saturating_duration_since(Instant::now()).max(Duration::from_millis(100));
    let stdout = stdout.recv_timeout(left).map_err(|_| TimedOut)?;
    let stderr = stderr.recv_timeout(left).map_err(|_| TimedOut)?;
    Ok(Finished { code: status.code(), stdout, stderr: String::from_utf8_lossy(&stderr).trim().to_owned() })
}

fn drain(pipe: Option<impl Read + Send + 'static>) -> Result<Receiver<Vec<u8>>> {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new().name("nitfix-pipe".into()).spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut bytes);
        }
        let _ = tx.send(bytes);
    })?;
    Ok(rx)
}

/// Like [`output`], but a failing exit code is an error and stdout is text.
pub fn run<S: AsRef<OsStr>>(tool: &str, args: &[S], timeout: Duration) -> Result<String> {
    let done = output(tool, args, timeout)?;
    if done.code != Some(0) {
        let reason = if done.stderr.is_empty() { format!("exit code {:?}", done.code) } else { done.stderr };
        bail!("{tool} failed: {reason}");
    }
    Ok(String::from_utf8_lossy(&done.stdout).trim_end_matches('\n').to_owned())
}

/// Ends every process of this user with exactly this name. None running is fine.
pub fn kill_all(name: &str) -> Result<()> {
    let done = output("/usr/bin/killall", &["--", name], Duration::from_secs(5))?;
    if done.code == Some(0) || done.stderr.contains("No matching processes") {
        return Ok(());
    }
    bail!("{name} could not be restarted: {}", done.stderr)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScriptError {
    /// The user has not allowed this app to control the target.
    NotAllowed,
    /// The target app is not running.
    NotRunning,
    Timeout,
    /// The user cancelled a dialog.
    Cancelled,
    Failed {
        code: i32,
        message: String,
    },
}

impl fmt::Display for ScriptError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAllowed => out.write_str("Allow Nitfix to control this app in Privacy & Security > Automation"),
            Self::NotRunning => out.write_str("The app is not running"),
            Self::Timeout => out.write_str("The app did not respond"),
            Self::Cancelled => out.write_str("Cancelled"),
            Self::Failed { message, .. } => out.write_str(message),
        }
    }
}

impl std::error::Error for ScriptError {}

/// Runs AppleScript. Pass values through `args` and read them in `on run argv`; never paste them
/// into the source.
pub fn osascript(source: &str, args: &[&str], timeout: Duration) -> Result<String, ScriptError> {
    let args: Vec<&str> = ["-e", source, "--"].into_iter().chain(args.iter().copied()).collect();
    let failed = |message: String| ScriptError::Failed { code: 0, message };
    let done = output("/usr/bin/osascript", &args, timeout)
        .map_err(|error| if error.is::<TimedOut>() { ScriptError::Timeout } else { failed(error.to_string()) })?;
    if done.code != Some(0) {
        return Err(script_error(&done.stderr));
    }
    let mut text = String::from_utf8(done.stdout).map_err(|_| failed("The script returned unreadable text".into()))?;
    if text.ends_with('\n') {
        text.pop();
    }
    Ok(text)
}

/// Reads the code osascript prints last, as in `12:30: execution error: Not allowed (-1743)`.
fn script_error(stderr: &str) -> ScriptError {
    let text = stderr.trim();
    let split = text.strip_suffix(')').and_then(|text| text.rsplit_once(" ("));
    let (message, code) = match split.and_then(|(message, code)| Some((message, code.parse::<i32>().ok()?))) {
        Some(found) => found,
        None => (text, 0),
    };
    match code {
        -1743 | -1744 => ScriptError::NotAllowed,
        -600 | -609 => ScriptError::NotRunning,
        -1712 => ScriptError::Timeout,
        -128 => ScriptError::Cancelled,
        _ => ScriptError::Failed {
            code,
            message: message.rsplit_once("error: ").map_or(message, |(_, reason)| reason).to_owned(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slow_commands_are_stopped() {
        let start = Instant::now();
        let error = output("/bin/sleep", &["30"], Duration::from_millis(100)).expect_err("must time out");
        assert!(error.is::<TimedOut>());
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn large_output_does_not_block_and_failures_carry_stderr() -> Result<()> {
        let text = run("/usr/bin/seq", &["1", "50000"], Duration::from_secs(10))?;
        assert!(text.ends_with("\n50000"));
        let error = run("/bin/ls", &["/nitfix-missing"], Duration::from_secs(5)).expect_err("must fail");
        assert!(error.to_string().contains("No such file"));
        Ok(())
    }

    #[test]
    fn script_arguments_arrive_unchanged() {
        let source = "on run argv\nreturn item 1 of argv\nend run";
        let value = "a \"quoted\" -e value\n";
        assert_eq!(osascript(source, &[value], Duration::from_secs(20)).as_deref(), Ok(value));
    }

    #[test]
    fn script_errors_are_typed() {
        assert_eq!(
            script_error("0:5: execution error: Not authorized to send Apple events to Finder. (-1743)"),
            ScriptError::NotAllowed
        );
        assert_eq!(script_error("0:5: execution error: User canceled. (-128)"), ScriptError::Cancelled);
        assert_eq!(
            script_error("0:5: execution error: Can’t get item 1. (-1728)"),
            ScriptError::Failed { code: -1728, message: "Can’t get item 1.".into() }
        );
    }
}
