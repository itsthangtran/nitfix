use crate::process::{capture, run};
use anyhow::Result;
use std::{path::Path, process::Command};

pub const AD_HOC: &str = "-";
pub const DEVELOPER_ID: &str = "Developer ID Application";

/// The first valid signing identity whose name starts with `kind`.
pub fn identity(kind: &str) -> Result<Option<String>> {
    Ok(find(
        &capture(Command::new("security").args(["find-identity", "-v", "-p", "codesigning"]))?,
        kind,
    ))
}

fn find(listing: &str, kind: &str) -> Option<String> {
    listing
        .lines()
        .filter_map(|line| line.split('"').nth(1))
        .find(|name| name.starts_with(kind))
        .map(str::to_owned)
}

pub fn sign(
    path: &Path,
    identity: &str,
    identifier: &str,
    entitlements: Option<&Path>,
) -> Result<()> {
    let mut command = Command::new("codesign");
    command.args([
        "--force",
        "--options",
        "runtime",
        "--sign",
        identity,
        "--identifier",
        identifier,
    ]);
    // Notarization needs a secure timestamp; other builds should sign offline.
    command.arg(if identity.starts_with(DEVELOPER_ID) {
        "--timestamp"
    } else {
        "--timestamp=none"
    });
    if let Some(entitlements) = entitlements {
        command.arg("--entitlements").arg(entitlements);
    }
    run(command.arg(path))
}

pub fn verify(app: &Path) -> Result<()> {
    run(Command::new("codesign")
        .args(["--verify", "--deep", "--strict", "--verbose=2"])
        .arg(app))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_first_identity_of_a_kind() {
        let listing = "  1) AA \"Developer ID Application: A (T1)\"\n  2) BB \"Apple Development: b@c.d (T2)\"\n  3) CC \"Apple Development: e@f.g (T3)\"\n     3 valid identities found\n";
        assert_eq!(
            find(listing, "Apple Development").as_deref(),
            Some("Apple Development: b@c.d (T2)")
        );
        assert_eq!(
            find("     0 valid identities found\n", "Apple Development"),
            None
        );
    }
}
