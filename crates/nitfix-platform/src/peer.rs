//! Decides which processes may talk to the control socket.
//!
//! Ad-hoc signatures carry no team, so an identifier alone proves nothing: anyone can sign with
//! it. The chain used instead starts at the code hash of this running process, which is also
//! what macOS ties its permissions to. That hash seals `_CodeSignature/CodeResources`, which
//! seals the code hash of every nested bundle. Once the bundle on disk validates against the
//! running code, the hashes of its parts are known to be the ones that were shipped.

use anyhow::{Context, Result, anyhow, bail, ensure};
use objc2_core_foundation::{CFData, CFDictionary, CFRetained, CFString, CFType, CFURL};
use objc2_security::{
    SecCSFlags, SecCode, SecRequirement, SecStaticCode, kSecCSCheckNestedCode, kSecCodeInfoUnique,
    kSecGuestAttributeAudit,
};
use std::{
    fmt::Write as _,
    os::{fd::AsRawFd, unix::net::UnixStream},
    path::{Path, PathBuf},
    ptr::{self, NonNull},
};

/// `audit_token_t`.
type AuditToken = [u32; 8];

/// The parts of this app that may connect.
pub struct Trusted(Vec<String>);

fn status(code: i32, what: &str) -> Result<()> {
    if code == 0 { Ok(()) } else { Err(anyhow!("{what} ({code})")) }
}

/// Takes over a result that the Security framework created.
fn owned<T: objc2_core_foundation::Type>(raw: *const T, what: &str) -> Result<CFRetained<T>> {
    let raw = NonNull::new(raw.cast_mut()).with_context(|| what.to_owned())?;
    // SAFETY: Not null. Every caller, all in this file, passes what a Create or Copy function stored
    // after it reported success: a live object of this type with one reference that is ours.
    Ok(unsafe { CFRetained::from_raw(raw) })
}

fn on_disk(code: &SecCode) -> Result<CFRetained<SecStaticCode>> {
    let mut found = ptr::null();
    let what = "The code has no file";
    // SAFETY: `found` is a local that can take the one object pointer the call stores.
    status(unsafe { code.copy_static_code(SecCSFlags::DefaultFlags, NonNull::from(&mut found)) }, what)?;
    owned(found, what)
}

fn location(code: &SecStaticCode) -> Result<PathBuf> {
    let mut url: *const CFURL = ptr::null();
    let what = "The code has no location";
    // SAFETY: `url` is a local that can take the one object pointer the call stores.
    status(unsafe { SecCode::copy_path(code, SecCSFlags::DefaultFlags, NonNull::from(&mut url)) }, what)?;
    Ok(owned(url, what)?.to_file_path().context(what)?.canonicalize()?)
}

fn at(path: &Path) -> Result<CFRetained<SecStaticCode>> {
    let url = CFURL::from_file_path(path).context("The path is not valid")?;
    let mut found = ptr::null();
    let what = format!("{} is not signed", path.display());
    // SAFETY: `found` is a local that can take the one object pointer the call stores.
    let made = unsafe { SecStaticCode::create_with_path(&url, SecCSFlags::DefaultFlags, NonNull::from(&mut found)) };
    status(made, &what)?;
    owned(found, &what)
}

fn code_hash(code: &SecStaticCode) -> Result<String> {
    let mut info: *const CFDictionary = ptr::null();
    let what = "The code has no signature";
    // SAFETY: `info` is a local that can take the one object pointer the call stores.
    let read = unsafe { SecCode::copy_signing_information(code, SecCSFlags::DefaultFlags, NonNull::from(&mut info)) };
    status(read, what)?;
    // SAFETY: SecCode.h names string keys for this dictionary, and every value is a CF object. The one
    // read here is checked with `downcast_ref`.
    let info: CFRetained<CFDictionary<CFString, CFType>> = unsafe { CFRetained::cast_unchecked(owned(info, what)?) };
    // SAFETY: A constant that Security sets before our code runs and never changes.
    let hash = info.get(unsafe { kSecCodeInfoUnique }).context(what)?;
    let hash = hash.downcast_ref::<CFData>().context(what)?;
    Ok(hash.to_vec().iter().fold(String::new(), |mut text, byte| {
        // Writing to a string cannot fail.
        let _ = write!(text, "{byte:02x}");
        text
    }))
}

fn requirement(text: &str) -> Result<CFRetained<SecRequirement>> {
    let mut made = ptr::null_mut();
    let what = "The code requirement is not valid";
    let text = CFString::from_str(text);
    let flags = SecCSFlags::DefaultFlags;
    // SAFETY: `made` is a local that can take the one object pointer the call stores.
    status(unsafe { SecRequirement::create_with_string(&text, flags, NonNull::from(&mut made)) }, what)?;
    owned(made, what)
}

fn audit_token(stream: &UnixStream) -> Result<AuditToken> {
    let mut token = AuditToken::default();
    let mut size = size_of::<AuditToken>() as libc::socklen_t;
    // SAFETY: `stream` keeps the descriptor open. The kernel writes at most `size` bytes, the size of
    // `token`, and any bytes are a valid `[u32; 8]`. A shorter answer is refused below.
    let read = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_LOCAL,
            libc::LOCAL_PEERTOKEN,
            token.as_mut_ptr().cast(),
            &raw mut size,
        )
    };
    if read != 0 {
        return Err(std::io::Error::last_os_error()).context("The caller is unknown");
    }
    ensure!(size as usize == size_of::<AuditToken>(), "The caller is unknown");
    Ok(token)
}

impl Trusted {
    /// Validates this app and remembers its nested `parts`, given as path below `Contents` and
    /// signing identifier. Reads the whole bundle, so call it once, from a worker thread.
    pub fn load(parts: &[(&str, &str)]) -> Result<Self> {
        let mut own = ptr::null_mut();
        let what = "This process is not signed";
        // SAFETY: `own` is a local that can take the one object pointer the call stores.
        status(unsafe { SecCode::copy_self(SecCSFlags::DefaultFlags, NonNull::from(&mut own)) }, what)?;
        let own = owned(own, what)?;
        // Compares the file on disk with the code that is running.
        // SAFETY: `own` is a live code object that we hold, and no requirement is allowed.
        let valid = unsafe { own.check_validity(SecCSFlags::DefaultFlags, None) };
        status(valid, "The app on disk is not the one that is running")?;
        Self::inside(&*on_disk(&own)?, parts)
    }

    fn inside(app: &SecStaticCode, parts: &[(&str, &str)]) -> Result<Self> {
        let contents = location(app)?.join("Contents");
        ensure!(contents.is_dir(), "Nitfix is not running from its app bundle");
        let parts = parts
            .iter()
            .map(|(path, identifier)| {
                let path = contents.join(path).canonicalize().with_context(|| format!("{path} is missing"))?;
                let hash = code_hash(&*at(&path)?)?;
                Ok(format!("identifier \"{identifier}\" and cdhash H\"{hash}\""))
            })
            .collect::<Result<Vec<_>>>()?;
        let nested = SecCSFlags(kSecCSCheckNestedCode);
        // SAFETY: `app` is a live static code object that the caller holds, the kind that nested code
        // can be checked for, and no requirement is allowed.
        status(unsafe { app.check_validity(nested, None) }, "The app bundle was changed after it was signed")?;
        Ok(Self(parts))
    }

    /// Accepts only a running process whose valid code is one of the parts.
    pub fn check(&self, stream: &UnixStream) -> Result<()> {
        let token = audit_token(stream)?;
        let bytes: Vec<u8> = token.iter().flat_map(|word| word.to_ne_bytes()).collect();
        let bytes = CFData::from_bytes(&bytes);
        // SAFETY: A constant that Security sets before our code runs and never changes.
        let attributes = CFDictionary::from_slices(&[unsafe { kSecGuestAttributeAudit }], &[&*bytes]);
        let mut code = ptr::null_mut();
        let what = "The caller has no code identity";
        // SAFETY: The dictionary pairs the audit key with `CFData` of a whole audit token, as that key
        // requires. No host means the system. `code` can take the one object pointer the call stores.
        let found = unsafe {
            SecCode::copy_guest_with_attributes(
                None,
                Some(attributes.as_opaque()),
                SecCSFlags::DefaultFlags,
                NonNull::from(&mut code),
            )
        };
        status(found, what)?;
        let code = owned(code, what)?;
        let path = location(&*on_disk(&code)?)?;
        // The hash names the exact code. The path says nothing more: macOS may run a downloaded app
        // from a temporary place.
        for part in &self.0 {
            // SAFETY: We hold the code object, and the requirement lives until the call returns.
            let valid = unsafe { code.check_validity(SecCSFlags::DefaultFlags, Some(&*requirement(part)?)) };
            if valid == 0 {
                return Ok(());
            }
        }
        bail!("{} is not part of Nitfix", path.display())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        os::unix::net::UnixListener,
        process::{Command, Stdio},
    };

    const PARTS: &[(&str, &str)] = &[("PlugIns/Part.appex", "test.nitfix.part")];
    const SOCKET: &str = "NITFIX_TEST_PEER_SOCKET";

    fn sign(path: &Path, identifier: &str) -> Result<()> {
        let done = Command::new("/usr/bin/codesign")
            .args(["--force", "--sign", "-", "--identifier", identifier])
            .arg(path)
            .output()?;
        ensure!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
        Ok(())
    }

    fn make_bundle(path: &Path, name: &str, kind: &str) -> Result<PathBuf> {
        fs::create_dir_all(path.join("Contents/MacOS"))?;
        let info = format!(
            "<plist version=\"1.0\"><dict><key>CFBundleExecutable</key><string>{name}</string>\
             <key>CFBundleIdentifier</key><string>test.nitfix.{name}</string>\
             <key>CFBundlePackageType</key><string>{kind}</string></dict></plist>"
        );
        fs::write(path.join("Contents/Info.plist"), info)?;
        let program = path.join("Contents/MacOS").join(name);
        fs::copy(std::env::current_exe()?, &program)?;
        Ok(program)
    }

    /// What the copied test program does when the test below starts it.
    #[test]
    fn connect_when_started_as_a_part() -> Result<()> {
        if let Some(socket) = std::env::var_os(SOCKET) {
            let mut stream = UnixStream::connect(socket)?;
            std::io::copy(&mut stream, &mut std::io::sink())?;
        }
        Ok(())
    }

    fn check_program(trusted: &Trusted, program: &Path, socket: &Path) -> Result<Result<()>> {
        if socket.exists() {
            fs::remove_file(socket)?;
        }
        let listener = UnixListener::bind(socket)?;
        let mut child = Command::new(program)
            .args(["--exact", "peer::tests::connect_when_started_as_a_part"])
            .envs([(SOCKET, socket)])
            .stdout(Stdio::null())
            .spawn()?;
        let (stream, _) = listener.accept()?;
        let result = trusted.check(&stream);
        drop(stream);
        child.wait()?;
        Ok(result)
    }

    #[test]
    fn only_the_sealed_part_of_the_bundle_is_accepted() -> Result<()> {
        let dir = PathBuf::from(format!("/tmp/nitfix-peer-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        let app = dir.join("Host.app");
        make_bundle(&app, "Host", "APPL")?;
        let part = app.join("Contents/PlugIns/Part.appex");
        let program = make_bundle(&part, "Part", "XPC!")?;
        sign(&part, "test.nitfix.part")?;
        sign(&app, "test.nitfix.host")?;
        let trusted = Trusted::inside(&*at(&app)?, PARTS)?;
        let socket = dir.join("s");
        check_program(&trusted, &program, &socket)??;

        let copy = dir.join("Part.appex");
        fs::create_dir_all(&copy)?;
        ensure!(Command::new("/bin/cp").arg("-R").arg(part.join("Contents")).arg(&copy).status()?.success());
        // The part may start from another copy of the app.
        let moved = copy.join("Contents/MacOS/Part");
        check_program(&trusted, &moved, &socket)??;
        sign(&copy, "test.nitfix.other")?;
        let renamed = check_program(&trusted, &moved, &socket)?;
        assert!(renamed.is_err_and(|error| error.to_string().contains("not part of Nitfix")));

        // Other code in the right place with the right identifier, while the app runs and before
        // it starts.
        fs::create_dir_all(part.join("Contents/Resources"))?;
        fs::write(part.join("Contents/Resources/extra"), "changed")?;
        fs::remove_file(&program)?;
        fs::copy(std::env::current_exe()?, &program)?;
        sign(&part, "test.nitfix.part")?;
        let replaced = check_program(&trusted, &program, &socket)?;
        assert!(replaced.is_err_and(|error| error.to_string().contains("not part of Nitfix")));
        assert!(Trusted::inside(&*at(&app)?, PARTS).is_err());
        fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn a_program_without_a_bundle_trusts_nobody() {
        assert!(Trusted::load(PARTS).is_err());
    }
}
