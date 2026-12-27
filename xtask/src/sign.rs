use crate::process::{capture, run};
use anyhow::{Context, Result, ensure};
use std::{
    env,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub const AD_HOC: &str = "-";
pub const DEVELOPER_ID: &str = "Developer ID Application";
/// SHA-1 of the self-signed certificate of every release since 0.2.1. macOS ties the permissions a person
/// gave to it, so another certificate makes everyone give them again. See docs/signing.md.
pub const RELEASE: &str = "0466451d406d293e89ac222408f19bb02d39a9e4";

fn release_keychain() -> Result<PathBuf> {
    let home = env::var_os("HOME").context("HOME is not set")?;
    Ok(Path::new(&home).join("Library/Keychains/nitfix-signing.keychain-db"))
}

/// Opens the keychain with the release key. It locks itself again after five minutes.
pub fn unlock_release() -> Result<()> {
    let keychain = release_keychain()?;
    ensure!(keychain.exists(), "{} is missing, see docs/signing.md", keychain.display());
    let password = capture(Command::new("security").args(["find-generic-password", "-s", "nitfix-signing", "-w"]))
        .context("the login keychain has no password for the release key, see docs/signing.md")?;
    // Through standard input, because every process can read arguments.
    let mut security =
        Command::new("security").arg("-i").stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    let mut input = security.stdin.take().context("security takes no input")?;
    writeln!(input, "unlock-keychain -p {} \"{}\"", password.trim(), keychain.display())?;
    drop(input);
    ensure!(security.wait()?.success(), "the release keychain did not open");
    Ok(())
}

/// Fails unless macOS will take `app` for the same app as every other release.
pub fn verify_release(app: &Path, identifier: &str) -> Result<()> {
    let same = format!("-R=identifier \"{identifier}\" and certificate leaf = H\"{RELEASE}\"");
    run(Command::new("codesign").args(["--verify", "--strict", &same]).arg(app))
}

/// The first valid signing identity whose name starts with `kind`.
pub fn identity(kind: &str) -> Result<Option<String>> {
    Ok(find(&capture(Command::new("security").args(["find-identity", "-v", "-p", "codesigning"]))?, kind))
}

fn find(listing: &str, kind: &str) -> Option<String> {
    listing.lines().filter_map(|line| line.split('"').nth(1)).find(|name| name.starts_with(kind)).map(str::to_owned)
}

pub fn sign(path: &Path, identity: &str, identifier: &str, entitlements: Option<&Path>) -> Result<()> {
    let mut command = Command::new("codesign");
    command.args(["--force", "--options", "runtime", "--sign", identity, "--identifier", identifier]);
    // Notarization needs a secure timestamp; other builds should sign offline.
    command.arg(if identity.starts_with(DEVELOPER_ID) { "--timestamp" } else { "--timestamp=none" });
    if identity == RELEASE {
        command.arg("--keychain").arg(release_keychain()?);
    }
    if let Some(entitlements) = entitlements {
        command.arg("--entitlements").arg(entitlements);
    }
    run(command.arg(path))
}

pub fn verify(app: &Path) -> Result<()> {
    run(Command::new("codesign").args(["--verify", "--deep", "--strict", "--verbose=2"]).arg(app))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_first_identity_of_a_kind() {
        let listing = "  1) AA \"Developer ID Application: A (T1)\"\n  2) BB \"Apple Development: b@c.d (T2)\"\n  3) CC \"Apple Development: e@f.g (T3)\"\n     3 valid identities found\n";
        assert_eq!(find(listing, "Apple Development").as_deref(), Some("Apple Development: b@c.d (T2)"));
        assert_eq!(find("     0 valid identities found\n", "Apple Development"), None);
    }
}
