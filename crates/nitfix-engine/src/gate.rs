//! Who may use the control socket.

use anyhow::{Result, bail};
use nitfix_platform::{log, peer::Trusted};
use std::{os::unix::net::UnixStream, sync::OnceLock};

const CONTROL: (&str, &str) = ("MacOS/nitfixctl", "io.github.itsthangtran.nitfix.ctl");

pub(crate) trait Gate: Send + Sync {
    /// Slow work before the first connection.
    fn prepare(&self) {}
    /// Fails for a caller that may not send requests.
    fn admit(&self, stream: &UnixStream) -> Result<()>;
}

/// Lets in this app's own `nitfixctl` in control builds, and nobody in a release.
#[derive(Default)]
pub(crate) struct OwnParts(OnceLock<Option<Trusted>>);

impl OwnParts {
    fn trusted(&self) -> Option<&Trusted> {
        let load = || {
            Trusted::load(&[CONTROL])
                .inspect_err(|error| log::error(format_args!("nitfixctl cannot connect: {error:#}")))
                .ok()
        };
        self.0.get_or_init(load).as_ref()
    }
}

impl Gate for OwnParts {
    fn prepare(&self) {
        if cfg!(feature = "control") {
            self.trusted();
        }
    }

    fn admit(&self, stream: &UnixStream) -> Result<()> {
        if !cfg!(feature = "control") {
            bail!("a release takes no requests");
        }
        match self.trusted() {
            Some(trusted) => trusted.check(stream),
            None => bail!("Nitfix could not verify its own app bundle"),
        }
    }
}
