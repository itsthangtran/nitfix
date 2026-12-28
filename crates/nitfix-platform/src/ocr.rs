//! Text in a picture, read on this Mac. Every call can take seconds.

use anyhow::{Result, anyhow};
use objc2::{AllocAnyThread, rc::autoreleasepool};
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep};
use objc2_foundation::{NSArray, NSData, NSDictionary};
use objc2_vision::{VNImageRequestHandler, VNRecognizeTextRequest, VNRequest};

/// One line of text per line in the picture. Empty when there is none.
pub fn text(image: &[u8]) -> Result<String> {
    autoreleasepool(|_| {
        let request = VNRecognizeTextRequest::new();
        request.setAutomaticallyDetectsLanguage(true);
        request.setUsesLanguageCorrection(true);
        let base: &VNRequest = &request;
        VNImageRequestHandler::initWithData_options(
            VNImageRequestHandler::alloc(),
            &NSData::with_bytes(image),
            &NSDictionary::new(),
        )
        .performRequests_error(&NSArray::from_slice(&[base]))
        .map_err(|error| anyhow!("{}", error.localizedDescription()))?;
        let lines = request.results();
        let lines = lines.iter().flatten().filter_map(|line| line.topCandidates(1).firstObject());
        Ok(lines.map(|line| line.string().to_string()).collect::<Vec<_>>().join("\n"))
    })
}

/// Any picture the system can open, as PNG.
pub fn to_png(image: &[u8]) -> Option<Vec<u8>> {
    autoreleasepool(|_| {
        let picture = NSBitmapImageRep::imageRepWithData(&NSData::with_bytes(image))?;
        // SAFETY: The properties are empty, so none has a wrong type.
        let png =
            unsafe { picture.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }?;
        Some(png.to_vec())
    })
}
