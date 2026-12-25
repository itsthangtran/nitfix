//! Asks the on-device model for a file name. Any failure means no suggestion, and the caller
//! keeps its own name.

use nitfix_platform::ai::{self, NameStyle};
use serde_json::json;
use std::{path::Path, time::Duration};

const TIMEOUT: Duration = Duration::from_secs(60);
/// Enough text for a name.
const TEXT_LIMIT: usize = 4000;

pub enum Subject<'a> {
    Image(&'a Path),
    Text(&'a str),
}

/// A clean name without extension. Takes seconds, so call it from a worker thread.
pub fn suggest_name(subject: &Subject) -> anyhow::Result<Option<String>> {
    let name = match subject {
        Subject::Image(path) => ai::describe_image(path, NameStyle::Sentence)?.name,
        Subject::Text(text) => {
            let text: String = text.chars().take(TEXT_LIMIT).collect();
            let answer = ai::request(&json!({"op": "name-text", "text": text, "style": "sentence"}), TIMEOUT)?;
            answer.get("name").and_then(|name| name.as_str()).unwrap_or_default().to_owned()
        }
    };
    Ok(clean(&name))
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
