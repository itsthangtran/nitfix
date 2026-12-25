//! Selected text under the pointer, through accessibility. Can block, so call it from a worker.

use crate::ax::{Element, Result};
use objc2_core_foundation::CFRange;

/// Whether a global point lies on selected text. Apps that do not describe their text say no.
pub fn is_at(at: (f64, f64)) -> bool {
    covers(at).unwrap_or(false)
}

fn covers((x, y): (f64, f64)) -> Result<bool> {
    let element = Element::at_position((x, y))?;
    let selected = element.range("AXSelectedTextRange")?;
    if selected.length <= 0 {
        return Ok(false);
    }
    let here = element.range_at((x, y))?;
    if !contains(selected, here.location) {
        return Ok(false);
    }
    // Beside a line the nearest character answers, so look at where it is.
    let frame = element.bounds(CFRange { location: here.location, length: 1 })?;
    Ok(x >= frame.x && x <= frame.x + frame.width && y >= frame.y && y <= frame.y + frame.height)
}

fn contains(range: CFRange, at: isize) -> bool {
    at >= range.location && at - range.location < range.length
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_ends_before_its_last_position() {
        let range = CFRange { location: 4, length: 3 };
        let inside: Vec<_> = (0..10).filter(|at| contains(range, *at)).collect();
        assert_eq!(inside, [4, 5, 6]);
    }
}
