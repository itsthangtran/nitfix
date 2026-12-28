//! QR codes and barcodes in a picture.

use anyhow::{Result, anyhow};
use objc2::{AllocAnyThread, rc::autoreleasepool};
use objc2_foundation::{NSArray, NSData, NSDictionary};
use objc2_vision::{VNDetectBarcodesRequest, VNImageRequestHandler, VNRequest};

/// Contents of every code in a picture, in the order the system finds them.
pub fn barcodes(image: &[u8]) -> Result<Vec<String>> {
    autoreleasepool(|_| {
        let handler = VNImageRequestHandler::initWithData_options(
            VNImageRequestHandler::alloc(),
            &NSData::with_bytes(image),
            &NSDictionary::new(),
        );
        // SAFETY: A plain `new`. Without a completion handler nothing else gets the request.
        let request = unsafe { VNDetectBarcodesRequest::new() };
        let base: &VNRequest = &request;
        handler
            .performRequests_error(&NSArray::from_slice(&[base]))
            .map_err(|error| anyhow!("{}", error.localizedDescription()))?;
        // SAFETY: The handler above has returned, so nobody writes the results while they are read.
        let found = unsafe { request.results() };
        let mut texts: Vec<String> = Vec::new();
        for code in found.iter().flatten() {
            // SAFETY: A finished observation never changes, and the binding retains the string.
            if let Some(text) = unsafe { code.payloadStringValue() }.map(|text| text.to_string())
                && !texts.contains(&text)
            {
                texts.push(text);
            }
        }
        Ok(texts)
    })
}
