//! Asks the on-device model for a file name. Any failure means no suggestion, and the caller
//! keeps its own name.

use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    time::Duration,
};

const TIMEOUT: Duration = Duration::from_secs(60);
/// Enough text for a name.
const TEXT_LIMIT: usize = 4000;

pub enum Subject<'a> {
    Image(&'a Path),
    Text(&'a str),
}

/// A clean name without extension. Takes seconds, so call it from a worker thread.
pub fn suggest_name(subject: &Subject) -> Option<String> {
    let request = match subject {
        Subject::Image(path) => json!({"op": "describe-image", "path": path.to_str()?, "style": "sentence"}),
        Subject::Text(text) => {
            json!({"op": "name-text", "text": text.chars().take(TEXT_LIMIT).collect::<String>(), "style": "sentence"})
        }
    };
    let answer = ask(&request).ok()?;
    clean(answer.get("name")?.as_str()?)
}

/// `Contents/Helpers/nitfix-ai` of the running app.
fn helper() -> Result<PathBuf> {
    let program = std::env::current_exe()?;
    Ok(program.parent().and_then(Path::parent).context("The app bundle is incomplete")?.join("Helpers/nitfix-ai"))
}

fn ask(request: &Value) -> Result<Value> {
    let mut child =
        Command::new(helper()?).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    if let Some(mut input) = child.stdin.take() {
        input.write_all(request.to_string().as_bytes())?;
    }
    let output = child.stdout.take().context("The helper has no output")?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut text = String::new();
        let _ = tx.send(std::io::BufReader::new(output).read_to_string(&mut text).map(|_| text));
    });
    let text = rx.recv_timeout(TIMEOUT);
    // Harmless when the helper already ended, and `wait` frees it either way.
    let _ = child.kill();
    child.wait()?;
    Ok(serde_json::from_str(&text??)?)
}

/// Keeps a suggestion usable as a visible file name of sensible length.
fn clean(name: &str) -> Option<String> {
    let mut name: String = name
        .chars()
        .map(|letter| if matches!(letter, '/' | ':') || letter.is_control() { ' ' } else { letter })
        .collect();
    while name.len() > 100 {
        name.pop();
    }
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let name = name.trim_start_matches('.').trim();
    (!name.is_empty()).then(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::clean;

    #[test]
    fn suggestions_become_plain_short_names() {
        assert_eq!(clean("  Trip: Kyoto/Osaka\nplan "), Some("Trip Kyoto Osaka plan".into()));
        assert_eq!(clean("..hidden"), Some("hidden".into()));
        assert_eq!(clean(" / "), None);
        assert!(clean(&"é".repeat(300)).is_some_and(|name| name.len() <= 100));
    }
}
