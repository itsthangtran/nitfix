//! Display size of MP4 and QuickTime files, read from the track headers.

use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

/// Header sizes beyond this are damage, not data.
const HEADER_LIMIT: u64 = 256;

struct Block {
    kind: [u8; 4],
    start: u64,
    end: u64,
}

/// Width and height with the rotation of the track applied.
pub fn size(path: &Path) -> Option<(i64, i64)> {
    let mut file = File::open(path).ok()?;
    let length = file.metadata().ok()?.len();
    let movie = blocks(&mut file, 0, length).into_iter().find(|block| &block.kind == b"moov")?;
    for track in blocks(&mut file, movie.start, movie.end).iter().filter(|block| &block.kind == b"trak") {
        let header = blocks(&mut file, track.start, track.end).into_iter().find(|block| &block.kind == b"tkhd");
        // Sound tracks have a size of zero.
        if let Some(size) =
            header.and_then(|header| track_size(&mut file, &header)).filter(|(width, height)| *width > 0 && *height > 0)
        {
            return Some(size);
        }
    }
    None
}

fn blocks(file: &mut File, mut at: u64, end: u64) -> Vec<Block> {
    let mut found = Vec::new();
    while at + 8 <= end && found.len() < 1000 {
        let mut head = [0u8; 8];
        if file.seek(SeekFrom::Start(at)).and_then(|_| file.read_exact(&mut head)).is_err() {
            break;
        }
        let [a, b, c, d, kind @ ..] = head;
        let mut start = at + 8;
        let size = match u32::from_be_bytes([a, b, c, d]) {
            0 => end - at,
            1 => {
                let mut large = [0u8; 8];
                if file.read_exact(&mut large).is_err() {
                    break;
                }
                start += 8;
                u64::from_be_bytes(large)
            }
            size => size.into(),
        };
        let Some(next) = at.checked_add(size).filter(|next| *next >= start && *next <= end) else { break };
        found.push(Block { kind, start, end: next });
        at = next;
    }
    found
}

fn track_size(file: &mut File, header: &Block) -> Option<(i64, i64)> {
    let mut bytes = Vec::new();
    file.seek(SeekFrom::Start(header.start)).ok()?;
    file.take((header.end - header.start).min(HEADER_LIMIT)).read_to_end(&mut bytes).ok()?;
    // Version 1 has 64-bit times.
    let matrix = if *bytes.first()? == 1 { 52 } else { 40 };
    let fixed = |index: usize| {
        let at = matrix + index * 4;
        Some(f64::from(i32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?)) / 65536.0)
    };
    let (a, b, c, d) = (fixed(0)?, fixed(1)?, fixed(3)?, fixed(4)?);
    let (width, height) = (fixed(9)?, fixed(10)?);
    let turned = |x: f64, y: f64| (width * x + height * y).abs().round() as i64;
    Some((turned(a.abs(), c.abs()), turned(b.abs(), d.abs())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::tests::Scratch;

    fn block(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        [&(body.len() as u32 + 8).to_be_bytes()[..], kind, body].concat()
    }

    fn track(width: i32, height: i32, matrix: [i32; 9]) -> Vec<u8> {
        let mut body = vec![0u8; 40];
        for value in matrix.into_iter().chain([width, height]) {
            body.extend((value << 16).to_be_bytes());
        }
        block(b"trak", &block(b"tkhd", &body))
    }

    #[test]
    fn the_first_visible_track_counts_with_its_rotation() {
        let scratch = Scratch::new();
        let sound = track(0, 0, [1, 0, 0, 0, 1, 0, 0, 0, 1]);
        let picture = track(1920, 1080, [0, 1, 0, -1, 0, 0, 0, 0, 1]);
        let movie =
            [block(b"ftyp", b"isom"), block(b"mdat", &[0; 99]), block(b"moov", &[sound, picture].concat())].concat();
        let path = scratch.0.join("a.mp4");
        std::fs::write(&path, &movie).expect("write");
        assert_eq!(size(&path), Some((1080, 1920)));
        std::fs::write(&path, &movie[..movie.len() - 60]).expect("write");
        assert_eq!(size(&path), None);
        std::fs::write(&path, b"not a movie at all").expect("write");
        assert_eq!(size(&path), None);
    }
}
