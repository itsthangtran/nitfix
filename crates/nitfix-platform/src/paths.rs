//! Folders the app owns or starts from.

use std::path::PathBuf;

pub fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_else(|| PathBuf::from("/var/empty"))
}

/// `~/Library/Application Support/Nitfix`. Not created here.
pub fn support_dir() -> PathBuf {
    home().join("Library/Application Support/Nitfix")
}
