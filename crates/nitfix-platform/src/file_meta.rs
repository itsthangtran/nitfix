//! File facts and changes that `std` does not cover: extended attributes, dates, the locked
//! flag, packages, folder colors, checksums and app bundles. Pictures live in [`crate::vision`].

use crate::main_thread;
use anyhow::{Context, Result, anyhow, bail};
use objc2::{
    AllocAnyThread,
    rc::{Retained, autoreleasepool},
    runtime::AnyObject,
};
use objc2_app_kit::{
    NSBitmapImageRep, NSColor, NSCompositingOperation, NSDeviceRGBColorSpace, NSGraphicsContext, NSImage,
    NSRectFillUsingOperation, NSWorkspace, NSWorkspaceIconCreationOptions,
};
use objc2_core_foundation::{CFNumber, CFString};
use objc2_core_services::MDItem;
use objc2_foundation::{
    NSArray, NSDate, NSDateFormatter, NSDateFormatterStyle, NSDictionary, NSFileManager,
    NSFileManagerItemReplacementOptions, NSLocale, NSPoint, NSPropertyListFormat, NSPropertyListSerialization, NSRect,
    NSSize, NSString, NSURL, NSURLAddedToDirectoryDateKey, NSURLTagNamesKey,
};
use std::{
    ffi::{CString, c_int, c_void},
    fs, io,
    os::{
        macos::fs::MetadataExt,
        unix::{ffi::OsStrExt, fs::PermissionsExt},
    },
    path::{Path, PathBuf},
    ptr,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const QUARANTINE: &str = "com.apple.quarantine";

fn c_path(path: &Path) -> Result<CString> {
    CString::new(path.as_os_str().as_bytes()).with_context(|| format!("{} is not a valid path", path.display()))
}

fn url(path: &Path) -> Result<Retained<NSURL>> {
    NSURL::from_file_path(path).ok_or_else(|| anyhow!("{} is not a valid path", path.display()))
}

fn os_error(path: &Path) -> anyhow::Error {
    anyhow::Error::from(io::Error::last_os_error()).context(name(path))
}

fn name(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}

/// Reads an extended attribute of the item itself, not of a link's target.
pub fn xattr(path: &Path, key: &str) -> Option<Vec<u8>> {
    let (path, key) = (c_path(path).ok()?, CString::new(key).ok()?);
    let read = |buffer: *mut c_void, size| unsafe {
        libc::getxattr(path.as_ptr(), key.as_ptr(), buffer, size, 0, libc::XATTR_NOFOLLOW)
    };
    let size = usize::try_from(read(ptr::null_mut(), 0)).ok()?;
    let mut bytes = vec![0u8; size];
    let size = usize::try_from(read(bytes.as_mut_ptr().cast(), size)).ok()?;
    bytes.truncate(size);
    Some(bytes)
}

pub fn set_xattr(path: &Path, key: &str, value: &[u8]) -> Result<()> {
    let (raw, key) = (c_path(path)?, CString::new(key)?);
    let done = unsafe {
        libc::setxattr(raw.as_ptr(), key.as_ptr(), value.as_ptr().cast(), value.len(), 0, libc::XATTR_NOFOLLOW)
    };
    if done == 0 { Ok(()) } else { Err(os_error(path)) }
}

/// Returns whether the attribute was there.
pub fn remove_xattr(path: &Path, key: &str) -> Result<bool> {
    let (raw, key) = (c_path(path)?, CString::new(key)?);
    if unsafe { libc::removexattr(raw.as_ptr(), key.as_ptr(), libc::XATTR_NOFOLLOW) } == 0 {
        return Ok(true);
    }
    if io::Error::last_os_error().raw_os_error() == Some(libc::ENOATTR) { Ok(false) } else { Err(os_error(path)) }
}

/// Text that Spotlight can search and Get Info shows, for example key `kMDItemDescription`.
pub fn set_spotlight_text(path: &Path, key: &str, text: &str) -> Result<()> {
    let text = NSString::from_str(text);
    let text: &AnyObject = &text;
    let data = unsafe {
        NSPropertyListSerialization::dataWithPropertyList_format_options_error(
            text,
            NSPropertyListFormat::BinaryFormat_v1_0,
            0,
        )
    }
    .map_err(|error| anyhow!("{}", error.localizedDescription()))?;
    set_xattr(path, &format!("com.apple.metadata:{key}"), &data.to_vec())
}

pub fn is_quarantined(path: &Path) -> bool {
    xattr(path, QUARANTINE).is_some()
}

/// The app that downloaded the file. AirDrop writes `sharingd`.
pub fn quarantine_agent(path: &Path) -> Option<String> {
    let value = String::from_utf8(xattr(path, QUARANTINE)?).ok()?;
    value.split(';').nth(2).map(str::to_owned)
}

/// Removes the quarantine attribute from an item and everything inside it.
pub fn unquarantine(path: &Path) -> Result<()> {
    remove_xattr(path, QUARANTINE)?;
    if fs::symlink_metadata(path)?.is_dir() {
        for entry in fs::read_dir(path)? {
            unquarantine(&entry?.path())?;
        }
    }
    Ok(())
}

/// Whether Finder shows this folder as one file.
pub fn is_package(path: &Path) -> bool {
    autoreleasepool(|_| {
        path.to_str().is_some_and(|path| NSWorkspace::sharedWorkspace().isFilePackageAtPath(&NSString::from_str(path)))
    })
}

fn system_time(date: &NSDate) -> Option<SystemTime> {
    let seconds = date.timeIntervalSince1970();
    if seconds >= 0.0 { UNIX_EPOCH.checked_add(Duration::try_from_secs_f64(seconds).ok()?) } else { None }
}

fn ns_date(time: SystemTime) -> Retained<NSDate> {
    let seconds = match time.duration_since(UNIX_EPOCH) {
        Ok(after) => after.as_secs_f64(),
        Err(before) => -before.duration().as_secs_f64(),
    };
    NSDate::dateWithTimeIntervalSince1970(seconds)
}

/// When the item was put in its folder.
pub fn date_added(path: &Path) -> Option<SystemTime> {
    autoreleasepool(|_| {
        let mut value = None;
        unsafe { url(path).ok()?.getResourceValue_forKey_error(&mut value, NSURLAddedToDirectoryDateKey) }.ok()?;
        system_time(&*value?.downcast::<NSDate>().ok()?)
    })
}

/// The name Finder shows, translated for system folders.
pub fn display_name(path: &Path) -> String {
    autoreleasepool(|_| match path.to_str() {
        Some(path) => NSFileManager::defaultManager().displayNameAtPath(&NSString::from_str(path)).to_string(),
        None => name(path),
    })
}

/// Finder tag names.
pub fn tags(path: &Path) -> Vec<String> {
    autoreleasepool(|_| {
        let mut value = None;
        unsafe { url(path).ok()?.getResourceValue_forKey_error(&mut value, NSURLTagNamesKey) }.ok()?;
        let names = value?.downcast::<NSArray>().ok()?;
        Some(names.iter().filter_map(|name| name.downcast::<NSString>().ok()).map(|name| name.to_string()).collect())
    })
    .unwrap_or_default()
}

/// Date and time the way the user's region writes them.
pub fn format_date(time: SystemTime) -> String {
    autoreleasepool(|_| {
        NSDateFormatter::localizedStringFromDate_dateStyle_timeStyle(
            &ns_date(time),
            NSDateFormatterStyle::MediumStyle,
            NSDateFormatterStyle::MediumStyle,
        )
        .to_string()
    })
}

/// Local date only, or time only, the way the user's region writes them.
pub fn format_day(time: SystemTime, clock: bool) -> String {
    let (day, hour) = if clock {
        (NSDateFormatterStyle::NoStyle, NSDateFormatterStyle::ShortStyle)
    } else {
        (NSDateFormatterStyle::MediumStyle, NSDateFormatterStyle::NoStyle)
    };
    autoreleasepool(|_| {
        NSDateFormatter::localizedStringFromDate_dateStyle_timeStyle(&ns_date(time), day, hour).to_string()
    })
}

/// Local time in a fixed Unicode pattern such as `yyyy-MM-dd HH.mm`.
pub fn stamp(time: SystemTime, pattern: &str) -> String {
    autoreleasepool(|_| {
        let formatter = NSDateFormatter::new();
        formatter.setLocale(Some(&NSLocale::localeWithLocaleIdentifier(&NSString::from_str("en_US_POSIX"))));
        formatter.setDateFormat(Some(&NSString::from_str(pattern)));
        formatter.stringFromDate(&ns_date(time)).to_string()
    })
}

pub fn is_locked(metadata: &fs::Metadata) -> bool {
    metadata.st_flags() & libc::UF_IMMUTABLE != 0
}

/// Hidden by flag, unlike names that start with a dot.
pub fn is_flagged_hidden(metadata: &fs::Metadata) -> bool {
    metadata.st_flags() & libc::UF_HIDDEN != 0
}

/// Unlocks an item and everything inside it. Links are not followed.
pub fn unlock_all(path: &Path) -> Result<()> {
    set_locked(path, false)?;
    if fs::symlink_metadata(path)?.is_dir() {
        for entry in fs::read_dir(path)? {
            unlock_all(&entry?.path())?;
        }
    }
    Ok(())
}

/// Deletes a copy this app made, even when it is locked or read-only like its original. Missing is
/// a success. Never for an item of the user.
pub fn discard(path: &Path) -> Result<()> {
    let metadata = match fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        metadata => metadata?,
    };
    set_locked(path, false)?;
    if !metadata.is_dir() {
        return Ok(fs::remove_file(path)?);
    }
    let mode = metadata.permissions().mode();
    if mode & 0o700 != 0o700 {
        fs::set_permissions(path, fs::Permissions::from_mode(mode | 0o700))?;
    }
    for entry in fs::read_dir(path)? {
        discard(&entry?.path())?;
    }
    Ok(fs::remove_dir(path)?)
}

/// Gives a finished copy its name with `rename`. A locked item cannot be renamed, so the lock is
/// taken off for that moment. Locks deeper inside do not matter for a rename.
pub fn rename_copy(copy: &Path, rename: impl FnOnce() -> Result<PathBuf>) -> Result<PathBuf> {
    if !is_locked(&fs::symlink_metadata(copy)?) {
        return rename();
    }
    set_locked(copy, false)?;
    let named = rename()?;
    if let Err(error) = set_locked(&named, true) {
        discard(&named)?;
        return Err(error);
    }
    Ok(named)
}

/// The Locked box of Get Info.
pub fn set_locked(path: &Path, locked: bool) -> Result<()> {
    let flags = fs::symlink_metadata(path).with_context(|| name(path))?.st_flags();
    let wanted = if locked { flags | libc::UF_IMMUTABLE } else { flags & !libc::UF_IMMUTABLE };
    if flags == wanted || unsafe { libc::lchflags(c_path(path)?.as_ptr(), wanted) } == 0 {
        Ok(())
    } else {
        Err(os_error(path))
    }
}

/// Renames without ever replacing an item: an existing `to` is `AlreadyExists`.
pub fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    let path = |path: &Path| CString::new(path.as_os_str().as_bytes()).map_err(io::Error::from);
    let (raw_from, raw_to) = (path(from)?, path(to)?);
    if unsafe { libc::renamex_np(raw_from.as_ptr(), raw_to.as_ptr(), libc::RENAME_EXCL) } == 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() != Some(libc::ENOTSUP) {
        return Err(error);
    }
    // FAT and some network disks lack the exclusive rename.
    match fs::symlink_metadata(to) {
        Ok(_) => Err(io::ErrorKind::AlreadyExists.into()),
        Err(missing) if missing.kind() == io::ErrorKind::NotFound => fs::rename(from, to),
        Err(error) => Err(error),
    }
}

/// Copies an item with all its attributes, sharing disk space when possible. Links stay links.
/// Fails when `to` exists.
pub fn copy_item(from: &Path, to: &Path) -> Result<()> {
    autoreleasepool(|_| {
        NSFileManager::defaultManager()
            .copyItemAtURL_toURL_error(&*url(from)?, &*url(to)?)
            .map_err(|error| anyhow!("{}", error.localizedDescription()))
    })
}

/// Moves an item to the Trash and returns where it went.
pub fn trash(path: &Path) -> Result<PathBuf> {
    autoreleasepool(|_| {
        let mut place = None;
        NSFileManager::defaultManager()
            .trashItemAtURL_resultingItemURL_error(&*url(path)?, Some(&mut place))
            .map_err(|error| anyhow!("{}", error.localizedDescription()))?;
        Ok(place.and_then(|place| place.to_file_path()).unwrap_or_default())
    })
}

/// Puts `new` in the place of `original` in one step. The file keeps its tags, dates and rights.
pub fn replace_item(original: &Path, new: &Path) -> Result<()> {
    autoreleasepool(|_| {
        NSFileManager::defaultManager()
            .replaceItemAtURL_withItemAtURL_backupItemName_options_resultingItemURL_error(
                &*url(original)?,
                &*url(new)?,
                None,
                NSFileManagerItemReplacementOptions(0),
                None,
            )
            .map_err(|error| anyhow!("{}", error.localizedDescription()))
    })
}

/// Gives a folder a tinted icon; `None` goes back to the standard one.
pub fn set_folder_color(folder: &Path, color: Option<(f64, f64, f64)>) -> Result<()> {
    let path = folder.to_str().with_context(|| format!("{} is not a readable path", folder.display()))?.to_owned();
    let done = main_thread::call(move || {
        autoreleasepool(|_| {
            let path = NSString::from_str(&path);
            let workspace = NSWorkspace::sharedWorkspace();
            let options = NSWorkspaceIconCreationOptions(0);
            // Read the standard icon from a folder that never has a custom one.
            let plain = || workspace.iconForFile(&NSString::from_str("/private/var/empty"));
            match color {
                None => workspace.setIcon_forFile_options(None, &path, options),
                Some(color) => tint(&plain(), color)
                    .is_some_and(|icon| workspace.setIcon_forFile_options(Some(&icon), &path, options)),
            }
        })
    })?;
    if done { Ok(()) } else { bail!("The color of {} could not be changed", name(folder)) }
}

fn tint(icon: &NSImage, (red, green, blue): (f64, f64, f64)) -> Option<Retained<NSImage>> {
    const SIDE: isize = 1024;
    let size = NSSize { width: SIDE as f64, height: SIDE as f64 };
    let area = NSRect { origin: NSPoint { x: 0.0, y: 0.0 }, size };
    let whole = NSRect::ZERO;
    let bitmap = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(), ptr::null_mut(), SIDE, SIDE, 8, 4, true, false, NSDeviceRGBColorSpace, 0, 0,
        )
    }?;
    let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&bitmap)?;
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&context));
    icon.drawInRect_fromRect_operation_fraction(area, whole, NSCompositingOperation::SourceOver, 1.0);
    // Takes hue and saturation from the color and keeps the light and shade of the icon.
    NSColor::colorWithSRGBRed_green_blue_alpha(red, green, blue, 1.0).set();
    NSRectFillUsingOperation(area, NSCompositingOperation::Color);
    icon.drawInRect_fromRect_operation_fraction(area, whole, NSCompositingOperation::DestinationIn, 1.0);
    NSGraphicsContext::restoreGraphicsState_class();
    let tinted = NSImage::initWithSize(NSImage::alloc(), size);
    tinted.addRepresentation(&bitmap);
    Some(tinted)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bundle {
    pub id: Option<String>,
    pub version: Option<String>,
}

/// Identifier and version of an app, also of an iPhone app installed on the Mac.
pub fn bundle(app: &Path) -> Option<Bundle> {
    let info = ["Contents/Info.plist", "WrappedBundle/Info.plist"]
        .iter()
        .map(|file| app.join(file))
        .find(|file| file.is_file())?;
    autoreleasepool(|_| {
        let info: Retained<NSDictionary<NSString, AnyObject>> =
            unsafe { NSDictionary::dictionaryWithContentsOfURL_error(&*url(&info).ok()?) }.ok()?;
        let text =
            |key: &str| Some(info.objectForKey(&NSString::from_str(key))?.downcast::<NSString>().ok()?.to_string());
        Some(Bundle {
            id: text("CFBundleIdentifier"),
            version: text("CFBundleShortVersionString").or_else(|| text("CFBundleVersion")),
        })
    })
}

/// A number Spotlight stores for a file, for example `kMDItemPixelWidth`.
pub fn spotlight_number(path: &Path, key: &str) -> Option<i64> {
    autoreleasepool(|_| {
        let item = unsafe { MDItem::new(None, Some(&CFString::from_str(path.to_str()?))) }?;
        unsafe { item.attribute(Some(&CFString::from_str(key))) }?.downcast_ref::<CFNumber>()?.as_i64()
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Digest {
    Md5,
    Sha1,
    Sha256,
    Sha384,
    Sha512,
}

type Update = unsafe extern "C" fn(*mut c_void, *const c_void, u32) -> c_int;
type Finish = unsafe extern "C" fn(*mut u8, *mut c_void) -> c_int;

macro_rules! common_crypto {
    ($($init:ident $update:ident $finish:ident)*) => {
        unsafe extern "C" {
            $(fn $init(context: *mut c_void) -> c_int;
            fn $update(context: *mut c_void, data: *const c_void, length: u32) -> c_int;
            fn $finish(digest: *mut u8, context: *mut c_void) -> c_int;)*
        }
    };
}

common_crypto! {
    CC_MD5_Init CC_MD5_Update CC_MD5_Final
    CC_SHA1_Init CC_SHA1_Update CC_SHA1_Final
    CC_SHA256_Init CC_SHA256_Update CC_SHA256_Final
    CC_SHA384_Init CC_SHA384_Update CC_SHA384_Final
    CC_SHA512_Init CC_SHA512_Update CC_SHA512_Final
}

/// Hashes data piece by piece with CommonCrypto.
pub struct Hasher {
    /// Larger than the largest context, which takes 208 bytes.
    context: [u64; 32],
    update: Update,
    finish: Finish,
    length: usize,
}

impl Hasher {
    pub fn new(digest: Digest) -> Self {
        type Init = unsafe extern "C" fn(*mut c_void) -> c_int;
        let (init, update, finish, length): (Init, Update, Finish, usize) = match digest {
            Digest::Md5 => (CC_MD5_Init, CC_MD5_Update, CC_MD5_Final, 16),
            Digest::Sha1 => (CC_SHA1_Init, CC_SHA1_Update, CC_SHA1_Final, 20),
            Digest::Sha256 => (CC_SHA256_Init, CC_SHA256_Update, CC_SHA256_Final, 32),
            Digest::Sha384 => (CC_SHA384_Init, CC_SHA384_Update, CC_SHA384_Final, 48),
            Digest::Sha512 => (CC_SHA512_Init, CC_SHA512_Update, CC_SHA512_Final, 64),
        };
        let mut context = [0u64; 32];
        unsafe { init(context.as_mut_ptr().cast()) };
        Self { context, update, finish, length }
    }

    pub fn update(&mut self, data: &[u8]) {
        for part in data.chunks(u32::MAX as usize) {
            unsafe { (self.update)(self.context.as_mut_ptr().cast(), part.as_ptr().cast(), part.len() as u32) };
        }
    }

    pub fn finish(mut self) -> Vec<u8> {
        let mut digest = vec![0u8; self.length];
        unsafe { (self.finish)(digest.as_mut_ptr(), self.context.as_mut_ptr().cast()) };
        digest
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: Vec<u8>) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    fn folder(name: &str) -> Result<PathBuf> {
        let dir = std::env::temp_dir().join(format!("nitfix-meta-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    #[test]
    fn digests_match_published_vectors() {
        let digest = |kind| {
            let mut hasher = Hasher::new(kind);
            hasher.update(b"a");
            hasher.update(b"bc");
            hex(hasher.finish())
        };
        assert_eq!(digest(Digest::Md5), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(digest(Digest::Sha1), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(digest(Digest::Sha256), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert!(digest(Digest::Sha384).starts_with("cb00753f45a35e8bb5a03d699ac65007"));
        assert!(digest(Digest::Sha512).ends_with("454d4423643ce80e2a9ac94fa54ca49f"));
    }

    #[test]
    fn renaming_never_replaces() -> Result<()> {
        let dir = folder("rename")?;
        let (from, to) = (dir.join("from"), dir.join("to"));
        fs::write(&from, "new")?;
        fs::write(&to, "old")?;
        assert_eq!(rename_new(&from, &to).expect_err("must fail").kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(&to)?, "old");
        fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn locked_files_resist_changes_until_unlocked() -> Result<()> {
        let dir = folder("lock")?;
        let file = dir.join("file");
        fs::write(&file, "x")?;
        set_locked(&file, true)?;
        assert!(is_locked(&fs::metadata(&file)?));
        assert!(fs::write(&file, "y").is_err());
        set_locked(&file, false)?;
        fs::write(&file, "y")?;
        fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn quarantine_is_removed_inside_folders_and_never_through_links() -> Result<()> {
        let dir = folder("quarantine")?;
        let outside = dir.join("outside");
        let app = dir.join("Sample.app");
        fs::create_dir_all(app.join("Contents"))?;
        let inner = app.join("Contents/tool");
        for path in [&outside, &inner] {
            fs::write(path, "x")?;
            set_xattr(path, QUARANTINE, b"0083;00000000;sharingd;")?;
        }
        std::os::unix::fs::symlink(&outside, app.join("link"))?;
        assert_eq!(quarantine_agent(&inner).as_deref(), Some("sharingd"));
        unquarantine(&app)?;
        assert!(!is_quarantined(&inner));
        assert!(is_quarantined(&outside));
        fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn a_new_file_was_added_just_now() -> Result<()> {
        let dir = folder("added")?;
        let file = dir.join("file");
        fs::write(&file, "x")?;
        let age = SystemTime::now().duration_since(date_added(&file).context("no date")?).unwrap_or_default();
        assert!(age < Duration::from_secs(60));
        fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
