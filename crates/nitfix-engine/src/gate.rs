//! Who may use the control socket, and what they may do without asking the user.

use anyhow::{Result, bail};
use nitfix_core::{FeatureId, Invocation, ipc::Request};
use nitfix_platform::{apps, log, panels, peer::Trusted};
use serde_json::Value;
use std::{os::unix::net::UnixStream, path::Path, sync::OnceLock};

const EXTENSIONS: [(&str, &str); 2] = [
    ("PlugIns/NitfixFinder.appex", "io.github.itsthangtran.nitfix.finder"),
    ("Extensions/NitfixIntents.appex", "io.github.itsthangtran.nitfix.intents"),
];
const CONTROL: (&str, &str) = ("MacOS/nitfixctl", "io.github.itsthangtran.nitfix.ctl");

pub(crate) trait Gate: Send + Sync {
    /// Slow work before the first connection.
    fn prepare(&self) {}
    /// Fails for a caller that may not send requests.
    fn admit(&self, stream: &UnixStream) -> Result<()>;
    /// Whether callers may make dangerous changes without a question.
    fn is_unattended(&self) -> bool;
    /// Asks the user and waits for the answer.
    fn confirm(&self, question: &Question) -> Result<bool>;
}

/// Lets in this app's own extensions, and `nitfixctl` in control builds.
#[derive(Default)]
pub(crate) struct OwnParts(OnceLock<Option<Trusted>>);

impl OwnParts {
    fn trusted(&self) -> Option<&Trusted> {
        let load = || {
            let mut parts = EXTENSIONS.to_vec();
            if cfg!(feature = "control") {
                parts.push(CONTROL);
            }
            Trusted::load(&parts)
                .inspect_err(|error| log::error(format_args!("no extension can connect: {error:#}")))
                .ok()
        };
        self.0.get_or_init(load).as_ref()
    }
}

impl Gate for OwnParts {
    fn prepare(&self) {
        self.trusted();
    }

    fn admit(&self, stream: &UnixStream) -> Result<()> {
        match self.trusted() {
            Some(trusted) => trusted.check(stream),
            None => bail!("Nitfix could not verify its own app bundle"),
        }
    }

    fn is_unattended(&self) -> bool {
        cfg!(feature = "control")
    }

    fn confirm(&self, question: &Question) -> Result<bool> {
        panels::confirm(&question.title, question.message, question.button)
    }
}

#[derive(Debug, PartialEq)]
pub(crate) struct Question {
    pub title: String,
    pub message: &'static str,
    pub button: &'static str,
}

/// What to ask before a dangerous request. A feature that asks by itself is told to do so.
pub(crate) fn question(request: &mut Request) -> Option<Question> {
    let Request::Run { id, invocation } = request else { return None };
    match id {
        FeatureId::ImportAppSettings => {
            if let Some(args) = invocation.args.as_object_mut() {
                args.remove("confirm");
            }
            None
        }
        // Without an app the feature lets the user choose one and confirm.
        FeatureId::ResetAppPermissions => {
            let path = || invocation.paths.first().map(|path| path.display().to_string());
            let app = invocation.args.get("app").map(plain).or_else(path)?;
            Some(Question {
                title: format!("Reset the privacy permissions of {}?", app_name(&app)),
                message: "A shortcut asked for this. The app has to ask again for access to your files, camera, \
                          microphone and everything else. If it is running, it quits and opens again.",
                button: "Reset",
            })
        }
        FeatureId::DefaultBrowser => {
            let bundle = invocation.args.get("bundle").map(plain).or_else(|| invocation.text.clone())?;
            (!is_set(invocation, "list") && !is_set(invocation, "open")).then(|| Question {
                title: format!("Make {} your default browser?", app_name(&bundle)),
                message: "A shortcut asked for this.",
                button: "Change",
            })
        }
        _ => None,
    }
}

fn is_set(invocation: &Invocation, key: &str) -> bool {
    invocation.args.get(key).and_then(Value::as_bool) == Some(true)
}

fn plain(value: &Value) -> String {
    value.as_str().map_or_else(|| value.to_string(), str::to_owned)
}

/// The name on disk next to the text that was sent, so the question never hides the target.
fn app_name(app: &str) -> String {
    let path = if app.starts_with('/') { Some(app.into()) } else { apps::locate(app) };
    let name = path.as_deref().and_then(Path::file_stem);
    name.map_or_else(|| app.to_owned(), |name| format!("{} ({app})", name.to_string_lossy()))
}
