//! Where a file came from, as its Spotlight attributes tell.

use crate::file_meta::xattr;
use std::path::Path;

/// Whether a screenshot tool marked the file as a capture.
pub fn is_capture(path: &Path) -> bool {
    xattr(path, "com.apple.metadata:kMDItemIsScreenCapture").is_some()
}

/// Whether the file came from the web or another Mac.
pub fn is_download(path: &Path) -> bool {
    xattr(path, "com.apple.metadata:kMDItemWhereFroms").is_some()
}
