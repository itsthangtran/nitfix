//! Metadata of JPEG XL files, which the system can read but not write. The picture itself stays
//! byte for byte the same.

use anyhow::{Result, bail};

const CONTAINER: &[u8] = b"\0\0\0\x0cJXL \r\n\x87\n";
const CODESTREAM: &[u8] = &[0xFF, 0x0A];
const GPS_TAG: u16 = 0x8825;

struct Section<'a> {
    kind: [u8; 4],
    whole: &'a [u8],
    body: &'a [u8],
}

fn sections(bytes: &[u8]) -> Result<Vec<Section<'_>>> {
    if bytes.starts_with(CODESTREAM) {
        return Ok(Vec::new());
    }
    if !bytes.starts_with(CONTAINER) {
        bail!("This is not a JPEG XL image");
    }
    let mut found = Vec::new();
    let mut rest = bytes;
    while !rest.is_empty() {
        let (Some(size), Some(kind)) = (be32(rest, 0), rest.get(4..8)) else { bail!("The image is damaged") };
        let (head, size) = match size {
            0 => (8, rest.len()),
            1 => match rest.get(8..16).and_then(|bytes| bytes.try_into().ok()).map(u64::from_be_bytes) {
                Some(size) => (16, usize::try_from(size)?),
                None => bail!("The image is damaged"),
            },
            size => (8, size as usize),
        };
        if size < head || size > rest.len() {
            bail!("The image is damaged");
        }
        let (whole, next) = rest.split_at(size);
        found.push(Section { kind: [kind[0], kind[1], kind[2], kind[3]], whole, body: &whole[head..] });
        rest = next;
    }
    Ok(found)
}

fn be32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

pub fn has_location(bytes: &[u8]) -> bool {
    sections(bytes).is_ok_and(|sections| {
        sections.iter().any(|section| match &section.kind {
            b"Exif" => without_gps(section.body) != Cleaned::Same,
            b"xml " => without_gps_text(section.body) != Cleaned::Same,
            // Compressed, so it cannot be ruled out.
            b"brob" => section.body.starts_with(b"Exif") || section.body.starts_with(b"xml "),
            _ => false,
        })
    })
}

/// Removes the location, or every metadata section.
pub fn strip(bytes: &[u8], everything: bool) -> Result<Vec<u8>> {
    let sections = sections(bytes)?;
    if sections.is_empty() {
        return Ok(bytes.to_vec());
    }
    let mut output = Vec::with_capacity(bytes.len());
    for Section { kind, whole, body } in sections {
        let changed = match &kind {
            // `brob` holds a compressed Exif or XMP section, `jumb` its signed history, and `jbrd`
            // rebuilds the JPEG this image came from, metadata included.
            b"brob" | b"jumb" | b"jbrd" => continue,
            b"Exif" | b"xml " if everything => continue,
            b"Exif" => without_gps(body),
            b"xml " => without_gps_text(body),
            _ => Cleaned::Same,
        };
        match changed {
            Cleaned::Without(body) => {
                output.extend((body.len() as u32 + 8).to_be_bytes());
                output.extend(kind);
                output.extend(body);
            }
            Cleaned::Same => output.extend(whole),
            Cleaned::Unclear => {}
        }
    }
    Ok(output)
}

/// A metadata section after looking for the location.
#[derive(Debug, PartialEq)]
enum Cleaned {
    /// It has no location.
    Same,
    Without(Vec<u8>),
    /// It may have a location that cannot be cut out, so the whole section has to go.
    Unclear,
}

struct Tiff<'a> {
    bytes: &'a mut [u8],
    little: bool,
}

impl Tiff<'_> {
    fn u16(&self, at: usize) -> Option<u16> {
        let bytes = self.bytes.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if self.little { u16::from_le_bytes(bytes) } else { u16::from_be_bytes(bytes) })
    }

    fn u32(&self, at: usize) -> Option<usize> {
        let bytes = self.bytes.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(if self.little { u32::from_le_bytes(bytes) } else { u32::from_be_bytes(bytes) } as usize)
    }

    fn clear(&mut self, at: usize, length: usize) {
        if let Some(bytes) = at.checked_add(length).and_then(|end| self.bytes.get_mut(at..end)) {
            bytes.fill(0);
        }
    }
}

fn without_gps(body: &[u8]) -> Cleaned {
    match cut_gps(body) {
        Some(Some(output)) => Cleaned::Without(output),
        Some(None) => Cleaned::Same,
        None => Cleaned::Unclear,
    }
}

/// The Exif section without its GPS part, `Some(None)` when it has none, or `None` when it is
/// damaged.
fn cut_gps(body: &[u8]) -> Option<Option<Vec<u8>>> {
    let mut output = body.to_vec();
    // The section starts with the distance to the TIFF header.
    let start = be32(body, 0)? as usize + 4;
    let bytes = output.get_mut(start..)?;
    let little = bytes.starts_with(b"II");
    if !little && !bytes.starts_with(b"MM") {
        return None;
    }
    let mut tiff = Tiff { bytes, little };
    let table = tiff.u32(4)?;
    let count = usize::from(tiff.u16(table)?);
    // Closing the gap in the table also moves the pointer to the next one behind it.
    let end = table + 2 + count * 12 + 4;
    if end > tiff.bytes.len() {
        return None;
    }
    let Some(entry) = (0..count).map(|index| table + 2 + index * 12).find(|at| tiff.u16(*at) == Some(GPS_TAG)) else {
        return Some(None);
    };
    let gps = tiff.u32(entry + 8)?;
    for index in 0..usize::from(tiff.u16(gps).unwrap_or(0)) {
        let at = gps + 2 + index * 12;
        let (Some(kind), Some(items)) = (tiff.u16(at + 2), tiff.u32(at + 4)) else { break };
        let size = items.saturating_mul(match kind {
            3 | 8 => 2,
            4 | 9 | 11 => 4,
            5 | 10 | 12 => 8,
            _ => 1,
        });
        if size > 4
            && let Some(data) = tiff.u32(at + 8)
        {
            tiff.clear(data, size);
        }
        tiff.clear(at, 12);
    }
    tiff.clear(gps, 2);
    tiff.bytes.copy_within(entry + 12..end, entry);
    tiff.clear(end - 12, 12);
    let count = count as u16 - 1;
    let count = if little { count.to_le_bytes() } else { count.to_be_bytes() };
    tiff.bytes[table..table + 2].copy_from_slice(&count);
    Some(Some(output))
}

/// XMP without `exif:GPS…` attributes and elements.
fn without_gps_text(body: &[u8]) -> Cleaned {
    match cut_gps_text(body) {
        // Another prefix than the usual one is legal.
        Some(text) if text.contains(":GPS") => Cleaned::Unclear,
        Some(text) if text.len() == body.len() => Cleaned::Same,
        Some(text) => Cleaned::Without(text.into_bytes()),
        None => Cleaned::Unclear,
    }
}

fn cut_gps_text(body: &[u8]) -> Option<String> {
    const MARK: &str = "exif:GPS";
    // XMP in UTF-16 would hide the mark.
    let mut text = String::from_utf8(body.to_vec()).ok()?;
    if text.trim_end_matches('\0').contains('\0') {
        return None;
    }
    while let Some(at) = text.find(MARK) {
        let name_length = text[at..].find(|c: char| !c.is_ascii_alphanumeric() && c != ':').unwrap_or(text.len() - at);
        let after = &text[at + name_length..];
        let (start, end) = if text[..at].ends_with('<') {
            let close = format!("</{}>", &text[at..at + name_length]);
            let tag_end = after.find('>')? + at + name_length + 1;
            let end =
                if text[..tag_end].ends_with("/>") { tag_end } else { text[at..].find(&close)? + at + close.len() };
            (at - 1, end)
        } else {
            let quote = after.find(['"', '\''])?;
            let mark = after[quote..].chars().next()?;
            let close = after[quote + 1..].find(mark)?;
            (at, at + name_length + quote + 1 + close + 1)
        };
        text.replace_range(start..end, "");
    }
    Some(text)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    fn section(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        [&(body.len() as u32 + 8).to_be_bytes()[..], kind, body].concat()
    }

    /// Orientation and GPS in one table; the GPS table points at a latitude.
    fn exif() -> Vec<u8> {
        let mut tiff = b"MM\0*\0\0\0\x08".to_vec();
        tiff.extend([0, 2]);
        tiff.extend([0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0]);
        tiff.extend([0x88, 0x25, 0, 4, 0, 0, 0, 1, 0, 0, 0, 38]);
        tiff.extend([0, 0, 0, 0]);
        tiff.extend([0, 1]);
        tiff.extend([0, 2, 0, 5, 0, 0, 0, 1, 0, 0, 0, 56]);
        tiff.extend([0, 0, 0, 0]);
        tiff.extend(*b"LATITUDE");
        [&[0; 4][..], &tiff].concat()
    }

    pub fn sample() -> Vec<u8> {
        let xmp = br#"<x exif:GPSLatitude="10,5N" tiff:Model="Camera"><exif:GPSAltitude>4</exif:GPSAltitude><exif:GPSStatus/></x>"#;
        [
            CONTAINER,
            &section(b"ftyp", b"jxl "),
            &section(b"Exif", &exif()),
            &section(b"xml ", xmp),
            &section(b"jxlc", b"pixels"),
        ]
        .concat()
    }

    #[test]
    fn location_goes_and_the_rest_stays() -> Result<()> {
        assert!(has_location(&sample()));
        let clean = strip(&sample(), false)?;
        assert!(!has_location(&clean));
        let contains = |part: &[u8]| clean.windows(part.len()).any(|window| window == part);
        assert!(contains(b"pixels") && contains(b"tiff:Model=\"Camera\"") && contains(&[0x01, 0x12, 0, 3]));
        assert!(!contains(b"LATITUDE") && !contains(b"GPS"));
        assert_eq!(sections(&clean)?.len(), 5);
        Ok(())
    }

    #[test]
    fn a_location_that_cannot_be_cut_out_takes_its_section_along() -> Result<()> {
        let picture = [CONTAINER, &section(b"ftyp", b"jxl "), &section(b"jxlc", b"pixels")].concat();
        let whole = exif();
        let utf16: Vec<u8> = "<x exif:GPSLatitude='1'/>".encode_utf16().flat_map(u16::to_le_bytes).collect();
        for (kind, body) in [
            (b"brob", &b"Exifcompressed"[..]),
            (b"brob", b"xml compressed"),
            (b"Exif", &whole[..whole.len() - 40]),
            (b"xml ", &utf16),
            (b"xml ", b"<x xmlns:e='http://ns.adobe.com/exif/1.0/' e:GPSLatitude='1'/>"),
            (b"xml ", b"<x exif:GPSLatitude='1"),
        ] {
            let image = [&picture[..], &section(kind, body)].concat();
            assert!(has_location(&image), "{body:?}");
            assert_eq!(strip(&image, false)?, picture, "{body:?}");
        }
        let harmless = [&picture[..], &section(b"xml ", b"<x dc:title='GPS'/>")].concat();
        assert!(!has_location(&harmless));
        assert_eq!(strip(&harmless, false)?, harmless);
        Ok(())
    }

    #[test]
    fn removing_everything_keeps_only_the_picture() -> Result<()> {
        let expected = [CONTAINER, &section(b"ftyp", b"jxl "), &section(b"jxlc", b"pixels")].concat();
        assert_eq!(strip(&sample(), true)?, expected);
        let bare = [CODESTREAM, b"pixels"].concat();
        assert_eq!(strip(&bare, true)?, bare);
        Ok(())
    }

    #[test]
    fn damaged_files_are_refused() {
        let whole = sample();
        assert!(strip(&whole[..whole.len() - 1], true).is_err());
        assert!(strip(b"GIF89a", true).is_err());
        assert!(!has_location(&whole[..40]));
    }
}
