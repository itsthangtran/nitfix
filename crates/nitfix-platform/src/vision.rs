//! QR codes and barcodes in pictures.

use anyhow::{Result, anyhow};
use objc2::{AllocAnyThread, rc::autoreleasepool};
use objc2_foundation::{NSArray, NSData, NSDictionary};
use objc2_vision::{VNDetectBarcodesRequest, VNImageRequestHandler, VNRequest};

/// Contents of every code in the picture, in the order the system finds them.
pub fn barcodes_in(image: &[u8]) -> Result<Vec<String>> {
    autoreleasepool(|_| {
        let handler = VNImageRequestHandler::initWithData_options(
            VNImageRequestHandler::alloc(),
            &NSData::with_bytes(image),
            &NSDictionary::new(),
        );
        let request = unsafe { VNDetectBarcodesRequest::new() };
        let base: &VNRequest = &request;
        handler
            .performRequests_error(&NSArray::from_slice(&[base]))
            .map_err(|error| anyhow!("{}", error.localizedDescription()))?;
        let found = unsafe { request.results() };
        let mut texts: Vec<String> = Vec::new();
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
