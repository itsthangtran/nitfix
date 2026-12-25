//! What the engine needs from macOS, so tests can run without touching the machine.

use anyhow::Result;
use nitfix_core::{Input, Permission, Signal, Verdict, settings::Hotkey};
use nitfix_platform::{apps, defaults, hotkeys, panels, permissions, signals, tap};
use std::path::{Path, PathBuf};

/// Stops its source when dropped.
pub(crate) type Guard = Box<dyn Send>;
pub(crate) type OnInput = Box<dyn FnMut(&Input) -> Verdict + Send>;

pub(crate) trait System: Send {
    fn granted(&self, permission: Permission) -> bool;
    fn frontmost(&self) -> Option<String>;
    fn tap(&self, on_input: OnInput, on_lost: Box<dyn FnOnce() + Send>) -> Result<Guard>;
    fn hotkey(&self, hotkey: Hotkey, on_press: Box<dyn Fn() + Send + Sync>) -> Result<Guard>;
    fn workspace(&self, sink: Box<dyn Fn(Signal) + Send + Sync>) -> Guard;
    fn pasteboard(&self, sink: Box<dyn Fn(Signal) + Send>) -> Result<Guard>;
    fn folder(&self, dir: &Path, sink: Box<dyn Fn(PathBuf) + Send>) -> Result<Guard>;
    /// Tells the user that something they asked for did not work. Must not block.
    fn show_failure(&self, title: &str, error: &anyhow::Error);
    /// Runs after every feature is disabled.
    fn finish(&self);
}

pub(crate) struct Mac;

impl System for Mac {
    fn granted(&self, permission: Permission) -> bool {
        permissions::check(permission)
    }

    fn frontmost(&self) -> Option<String> {
        apps::frontmost().map(|app| app.bundle)
    }

    fn tap(&self, on_input: OnInput, on_lost: Box<dyn FnOnce() + Send>) -> Result<Guard> {
        Ok(Box::new(tap::start(on_input, on_lost)?))
    }

    fn hotkey(&self, hotkey: Hotkey, on_press: Box<dyn Fn() + Send + Sync>) -> Result<Guard> {
        Ok(Box::new(hotkeys::register(hotkey, on_press)?))
    }

    fn workspace(&self, sink: Box<dyn Fn(Signal) + Send + Sync>) -> Guard {
        Box::new(signals::watch_workspace(sink))
    }

    fn pasteboard(&self, sink: Box<dyn Fn(Signal) + Send>) -> Result<Guard> {
        Ok(Box::new(signals::watch_pasteboard(sink)?))
    }

    fn folder(&self, dir: &Path, sink: Box<dyn Fn(PathBuf) + Send>) -> Result<Guard> {
        Ok(Box::new(signals::watch_folder(dir, sink)?))
    }

    fn show_failure(&self, title: &str, error: &anyhow::Error) {
        panels::failure(title, error);
    }

    fn finish(&self) {
        defaults::flush_restarts();
    }
}
