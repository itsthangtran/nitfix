//! Who may use the control socket.

use anyhow::{Result, bail};
use nitfix_platform::{log, peer::Trusted};
use std::{os::unix::net::UnixStream, sync::OnceLock};

const FINDER: (&str, &str) = ("PlugIns/NitfixFinder.appex", "io.github.itsthangtran.nitfix.finder");
const CONTROL: (&str, &str) = ("MacOS/nitfixctl", "io.github.itsthangtran.nitfix.ctl");

pub(crate) trait Gate: Send + Sync {
    /// Slow work before the first connection.
    fn prepare(&self) {}
    /// Fails for a caller that may not send requests.
    fn admit(&self, stream: &UnixStream) -> Result<()>;
}

/// Lets in this app's own Finder extension, and `nitfixctl` in control builds.
#[derive(Default)]
pub(crate) struct OwnParts(OnceLock<Option<Trusted>>);

impl OwnParts {
    fn trusted(&self) -> Option<&Trusted> {
        let load = || {
            let parts: &[_] = if cfg!(feature = "control") { &[FINDER, CONTROL] } else { &[FINDER] };
            Trusted::load(parts)
                .inspect_err(|error| log::error(format_args!("the Finder extension cannot connect: {error:#}")))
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
}
