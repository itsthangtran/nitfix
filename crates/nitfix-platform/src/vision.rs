//! What is inside picture files: barcodes, dimensions and embedded metadata.

use anyhow::{Context, Result, anyhow, bail};
use block2::RcBlock;
use objc2::{AllocAnyThread, rc::autoreleasepool, runtime::Bool};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType, CFURL, kCFNull};
use objc2_foundation::{NSArray, NSData, NSDictionary, NSURL};
use objc2_image_io::{
    CGImageDestination, CGImageMetadata, CGImageMetadataTag, CGImageSource, CGMutableImageMetadata,
    kCGImageDestinationMergeMetadata, kCGImageDestinationMetadata, kCGImagePropertyExifAuxDictionary,
    kCGImagePropertyExifDictionary, kCGImagePropertyGPSDictionary, kCGImagePropertyIPTCDictionary,
    kCGImagePropertyMakerAppleDictionary, kCGImagePropertyOrientation, kCGImagePropertyPNGDictionary,
    kCGImagePropertyPixelHeight, kCGImagePropertyPixelWidth, kCGImagePropertyTIFFDictionary,
};
use objc2_vision::{VNDetectBarcodesRequest, VNImageRequestHandler, VNRequest};
use std::{
    path::Path,
    ptr,
    ptr::NonNull,
    sync::{Arc, Mutex},
};

/// Contents of every QR code and barcode in an image, top to bottom as the system finds them.
pub fn barcodes(image: &Path) -> Result<Vec<String>> {
    autoreleasepool(|_| {
        let url = NSURL::from_file_path(image).with_context(|| format!("{} is not a valid path", image.display()))?;
        let handler = unsafe {
            VNImageRequestHandler::initWithURL_options(VNImageRequestHandler::alloc(), &url, &NSDictionary::new())
        };
        read_barcodes(&handler)
    })
}

/// The same for a picture that is not a file.
pub fn barcodes_in(image: &[u8]) -> Result<Vec<String>> {
    autoreleasepool(|_| {
        let image = NSData::with_bytes(image);
        read_barcodes(&VNImageRequestHandler::initWithData_options(
            VNImageRequestHandler::alloc(),
            &image,
            &NSDictionary::new(),
        ))
    })
}

fn read_barcodes(handler: &VNImageRequestHandler) -> Result<Vec<String>> {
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
}

type Properties = CFDictionary<CFString, CFType>;

fn source(path: &Path) -> Option<CFRetained<CGImageSource>> {
    let source = unsafe { CGImageSource::with_url(&*CFURL::from_file_path(path)?, None) }?;
    (unsafe { source.count() } > 0).then_some(source)
}

fn properties(source: &CGImageSource, index: usize) -> Option<CFRetained<Properties>> {
    unsafe { source.properties_at_index(index, None).map(|all| CFRetained::cast_unchecked(all)) }
}

fn number(properties: &Properties, key: &CFString) -> Option<i64> {
    properties.get(key)?.downcast_ref::<CFNumber>()?.as_i64()
}

/// Width and height as shown, with the orientation applied. Reads only the header.
pub fn image_size(path: &Path) -> Option<(i64, i64)> {
    autoreleasepool(|_| {
        let properties = properties(&*source(path)?, 0)?;
        let (width, height) = unsafe {
            (number(&properties, kCGImagePropertyPixelWidth)?, number(&properties, kCGImagePropertyPixelHeight)?)
        };
        let sideways =
            number(&properties, unsafe { kCGImagePropertyOrientation }).is_some_and(|orientation| orientation >= 5);
        Some(if sideways { (height, width) } else { (width, height) })
    })
}

/// Whether the image says where it was taken.
pub fn has_location(path: &Path) -> bool {
    autoreleasepool(|_| source(path).is_some_and(|source| located(&source)))
}

fn located(source: &CGImageSource) -> bool {
    (0..unsafe { source.count() }).any(|index| {
        properties(source, index).is_some_and(|all| all.get(unsafe { kCGImagePropertyGPSDictionary }).is_some())
    })
}

/// Writes a copy of `from` without its location, or without any metadata except orientation.
/// JPEG, HEIC, PNG and TIFF keep their exact pixels.
pub fn write_stripped(from: &Path, to: &Path, everything: bool) -> Result<()> {
    autoreleasepool(|_| {
        let source = source(from).ok_or_else(|| anyhow!("The image could not be read"))?;
        let kind = unsafe { source.r#type() }.ok_or_else(|| anyhow!("The image type is unknown"))?;
        // These two hold metadata apart from the pixels. PNG and TIFF ignore the edited metadata,
        // but they have no quality to lose when written again.
        let copied = matches!(kind.to_string().as_str(), "public.jpeg" | "public.heic");
        let supported = copied || matches!(kind.to_string().as_str(), "public.png" | "public.tiff");
        if !supported {
            bail!("Metadata can be removed from JPEG, JPEG XL, HEIC, PNG and TIFF images");
        }
        let count = unsafe { source.count() };
        let url = CFURL::from_file_path(to).ok_or_else(|| anyhow!("The new file could not be created"))?;
        let output = unsafe { CGImageDestination::with_url(&url, &kind, count, None) }
            .ok_or_else(|| anyhow!("The new file could not be created"))?;
        if !copied || !copy_with_metadata(&source, &output, everything) {
            // A failed copy uses up the destination.
            let output = unsafe { CGImageDestination::with_url(&url, &kind, count, None) }
                .ok_or_else(|| anyhow!("The new file could not be created"))?;
            for index in 0..count {
                let options = cleared(&source, index, everything);
                unsafe { output.add_image_from_source(&source, index, Some(options.as_opaque())) };
            }
            if !unsafe { output.finalize() } {
                bail!("The image could not be written");
            }
        }
        drop(output);
        let written = self::source(to).ok_or_else(|| anyhow!("The image could not be written"))?;
        if unsafe { written.count() } != count || located(&written) {
            bail!("The metadata could not be removed from this image");
        }
        Ok(())
    })
}

fn cleared(source: &CGImageSource, index: usize, everything: bool) -> CFRetained<Properties> {
    let orientation =
        properties(source, index).and_then(|all| number(&all, unsafe { kCGImagePropertyOrientation })).unwrap_or(1);
    let orientation = CFNumber::new_i64(orientation);
    let mut keys = vec![unsafe { kCGImagePropertyGPSDictionary }];
    if everything {
        keys.extend(unsafe {
            [
                kCGImagePropertyExifDictionary,
                kCGImagePropertyExifAuxDictionary,
                kCGImagePropertyTIFFDictionary,
                kCGImagePropertyIPTCDictionary,
                kCGImagePropertyMakerAppleDictionary,
                kCGImagePropertyPNGDictionary,
            ]
        });
    }
    let mut values: Vec<&CFType> = unsafe { kCFNull }.map(|null| vec![&**null; keys.len()]).unwrap_or_default();
    keys.truncate(values.len());
    if everything {
        keys.push(unsafe { kCGImagePropertyOrientation });
        values.push(&orientation);
    }
    CFDictionary::from_slices(&keys, &values)
}

fn copy_with_metadata(source: &CGImageSource, output: &CGImageDestination, everything: bool) -> bool {
    let metadata = if everything {
        let empty = unsafe { CGMutableImageMetadata::new() };
        let orientation =
            properties(source, 0).and_then(|all| number(&all, unsafe { kCGImagePropertyOrientation })).unwrap_or(1);
        let value = CFString::from_str(&orientation.to_string());
        if !unsafe { empty.set_value_with_path(None, &CFString::from_str("tiff:Orientation"), &value) } {
            return false;
        }
        empty
    } else {
        let Some(kept) = unsafe { source.metadata_at_index(0, None) }.and_then(|all| without_location(&all)) else {
            return false;
        };
        kept
    };
    let metadata: &CFType = &metadata;
    let merge: &CFType = CFBoolean::new(false);
    let keys = unsafe { [kCGImageDestinationMetadata, kCGImageDestinationMergeMetadata] };
    let options = CFDictionary::from_slices(&keys, &[metadata, merge]);
    unsafe { output.copy_image_source(source, Some(options.as_opaque()), ptr::null_mut()) }
}

fn without_location(all: &CGImageMetadata) -> Option<CFRetained<CGMutableImageMetadata>> {
    let kept = unsafe { CGMutableImageMetadata::new_copy(all) }?;
    let found: Arc<Mutex<Vec<String>>> = Arc::default();
    let sink = found.clone();
    let visit = RcBlock::new(move |path: NonNull<CFString>, _: NonNull<CGImageMetadataTag>| -> Bool {
        let path = unsafe { path.as_ref() }.to_string();
        if path.to_ascii_uppercase().contains("GPS")
            && let Ok(mut found) = sink.lock()
        {
            found.push(path);
        }
        Bool::YES
    });
    unsafe { all.enumerate_tags_using_block(None, None, RcBlock::as_ptr(&visit).cast()) };
    for path in found.lock().ok()?.iter() {
        unsafe { kept.remove_tag_with_path(None, &CFString::from_str(path)) };
    }
    Some(kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf};

    /// A 3 by 2 bitmap, the simplest picture ImageIO reads.
    fn bitmap() -> Vec<u8> {
        let mut bytes = b"BM".to_vec();
        for value in [54u32 + 24, 0, 54, 40, 3, 2] {
            bytes.extend(value.to_le_bytes());
        }
        bytes.extend([1, 0, 24, 0]);
        bytes.extend([0u8; 24]);
        bytes.extend([10, 200, 30, 90, 20, 250, 0, 0, 0, 0, 0, 0, 255, 255, 255, 7, 8, 9, 60, 70, 80, 0, 0, 0]);
        bytes
    }

    fn picture(dir: &Path, kind: &str) -> Result<PathBuf> {
        let plain = dir.join("plain.bmp");
        fs::write(&plain, bitmap())?;
        let source = source(&plain).context("bitmap")?;
        let to = dir.join(kind);
        let url = CFURL::from_file_path(&to).context("url")?;
        let output =
            unsafe { CGImageDestination::with_url(&url, &CFString::from_str(&format!("public.{kind}")), 1, None) }
                .context("destination")?;
        let (latitude, longitude, turned) = (CFNumber::new_f64(10.5), CFNumber::new_f64(5.5), CFNumber::new_i64(6));
        let (north, east) = (CFString::from_str("N"), CFString::from_str("E"));
        let keys = ["Latitude", "Longitude", "LatitudeRef", "LongitudeRef"].map(CFString::from_str);
        let place = CFDictionary::<CFString, CFType>::from_slices(
            &keys.each_ref().map(|key| &**key),
            &[&latitude, &longitude, &north, &east],
        );
        let model = CFString::from_str("Camera");
        let camera = CFDictionary::<CFString, CFType>::from_slices(&[&*CFString::from_str("Model")], &[&*model]);
        let keys =
            unsafe { [kCGImagePropertyGPSDictionary, kCGImagePropertyTIFFDictionary, kCGImagePropertyOrientation] };
        let options =
            CFDictionary::<CFString, CFType>::from_slices(&keys, &[place.as_opaque(), camera.as_opaque(), &turned]);
        unsafe { output.add_image_from_source(&source, 0, Some(options.as_opaque())) };
        assert!(unsafe { output.finalize() });
        Ok(to)
    }

    fn has_camera(path: &Path) -> bool {
        let all = source(path).and_then(|source| properties(&source, 0));
        let camera = all.and_then(|all| all.get(unsafe { kCGImagePropertyTIFFDictionary }));
        camera.is_some_and(|camera| {
            let camera: CFRetained<Properties> = unsafe { CFRetained::cast_unchecked(camera) };
            camera.get(&CFString::from_str("Model")).is_some()
        })
    }

    #[test]
    fn location_and_metadata_go_while_orientation_stays() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("nitfix-vision-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        for kind in ["jpeg", "heic", "png", "tiff"] {
            let from = picture(&dir, kind)?;
            assert!(has_location(&from), "{kind}");
            assert_eq!(image_size(&from), Some((2, 3)), "{kind}");
            let to = dir.join("stripped");
            write_stripped(&from, &to, false)?;
            assert!(!has_location(&to) && has_camera(&to), "{kind}");
            assert_eq!(image_size(&to), Some((2, 3)), "{kind}");
            write_stripped(&from, &to, true)?;
            assert!(!has_location(&to) && !has_camera(&to), "{kind}");
            assert_eq!(image_size(&to), Some((2, 3)), "{kind}");
        }
        assert!(write_stripped(&dir.join("plain.bmp"), &dir.join("stripped"), true).is_err());
        assert_eq!(image_size(&dir.join("missing")), None);
        fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
