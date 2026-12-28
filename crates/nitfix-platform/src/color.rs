//! The system magnifier that picks a color from the screen. Needs no permission.

use crate::main_thread;
use block2::RcBlock;
use objc2_app_kit::{NSColor, NSColorSampler, NSColorSpace};
use std::cell::RefCell;

/// Red, green and blue in sRGB. A wide gamut color can lie outside 0 to 1.
pub type Rgb = [f64; 3];

/// Returns at once. `done` runs on the main thread, with `None` when the user presses Escape.
pub fn pick(done: impl FnOnce(Option<Rgb>) + Send + 'static) {
    main_thread::run(move || {
        let done = RefCell::new(Some(done));
        let picked = RcBlock::new(move |color: *mut NSColor| {
            if let Some(done) = done.borrow_mut().take() {
                // SAFETY: Null after Escape, or a color that AppKit keeps alive until the block returns.
                done(unsafe { color.as_ref() }.and_then(read));
            }
        });
        // SAFETY: The handler runs on the main thread, where it was made, and takes the nullable color
        // that NSColorSampler.h declares. The session retains the sampler and the block until its end.
        unsafe { NSColorSampler::new().showSamplerWithSelectionHandler(&picked) };
    });
}

fn read(color: &NSColor) -> Option<Rgb> {
    let color = color.colorUsingColorSpace(&NSColorSpace::extendedSRGBColorSpace())?;
    Some([color.redComponent(), color.greenComponent(), color.blueComponent()])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wide_gamut_red_keeps_its_strength() {
        let color = NSColor::colorWithDisplayP3Red_green_blue_alpha(1.0, 0.0, 0.0, 1.0);
        let [red, green, _] = read(&color).expect("convertible");
        assert!(red > 1.05 && green < -0.1, "{red} {green}");
    }
}
