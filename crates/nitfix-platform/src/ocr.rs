//! Text and codes in a picture, read on this Mac. Every call can take seconds.

use anyhow::{Result, anyhow};
use objc2::{AllocAnyThread, rc::autoreleasepool};
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep};
use objc2_foundation::{NSArray, NSData, NSDictionary, NSLocale};
use objc2_vision::{VNDetectBarcodesRequest, VNImageRequestHandler, VNRecognizeTextRequest, VNRequest};

/// The languages the user reads, best first, for example `en-US`.
pub fn preferred_languages() -> Vec<String> {
    autoreleasepool(|_| NSLocale::preferredLanguages().iter().map(|language| language.to_string()).collect())
}

fn perform(image: &[u8], request: &VNRequest) -> Result<()> {
    let handler = VNImageRequestHandler::initWithData_options(
        VNImageRequestHandler::alloc(),
        &NSData::with_bytes(image),
        &NSDictionary::new(),
    );
    handler
        .performRequests_error(&NSArray::from_slice(&[request]))
        .map_err(|error| anyhow!("{}", error.localizedDescription()))
}

/// One line of text per line in the picture. Empty when there is none.
pub fn text(image: &[u8]) -> Result<String> {
    autoreleasepool(|_| {
        let request = VNRecognizeTextRequest::new();
        request.setAutomaticallyDetectsLanguage(true);
        request.setUsesLanguageCorrection(true);
        perform(image, &request)?;
        let lines = request.results();
        let lines = lines.iter().flatten().filter_map(|line| line.topCandidates(1).firstObject());
        Ok(lines.map(|line| line.string().to_string()).collect::<Vec<_>>().join("\n"))
    })
}

/// The contents of every QR code and barcode, each once.
pub fn codes(image: &[u8]) -> Result<Vec<String>> {
    autoreleasepool(|_| {
        let request = unsafe { VNDetectBarcodesRequest::new() };
        perform(image, &request)?;
        let found = unsafe { request.results() };
        let mut texts = Vec::new();
        for code in found.iter().flatten() {
            if let Some(text) = unsafe { code.payloadStringValue() }.map(|text| text.to_string())
                && !texts.contains(&text)
            {
                texts.push(text);
            }
        }
        Ok(texts)
    })
}

/// Any picture the system can open, as PNG.
pub fn to_png(image: &[u8]) -> Option<Vec<u8>> {
    autoreleasepool(|_| {
        let picture = NSBitmapImageRep::imageRepWithData(&NSData::with_bytes(image))?;
        let png =
            unsafe { picture.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }?;
        Some(png.to_vec())
    })
}
