//! Attached displays in the same global coordinates as input events and windows.

use crate::{Rect, main_thread};
use anyhow::{Result, anyhow};
use objc2::MainThreadMarker;
use objc2_app_kit::NSScreen;
use objc2_core_foundation::CGRect;
use objc2_core_graphics::CGDisplayIsBuiltin;
use objc2_foundation::{NSNumber, NSString};

#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    /// `CGDirectDisplayID`.
    pub id: u32,
    pub name: String,
    pub frame: Rect,
    /// The frame without the menu bar and Dock.
    pub visible: Rect,
    pub scale: f64,
    pub built_in: bool,
}

/// All displays. The first one holds the coordinate origin.
pub fn all() -> Result<Vec<Screen>> {
    main_thread::call(|| MainThreadMarker::new().map(read))?.ok_or_else(|| anyhow!("Displays are not available"))
}

/// The display under a point.
pub fn at(point: (f64, f64)) -> Result<Option<Screen>> {
    Ok(all()?.into_iter().find(|screen| screen.frame.contains(point)))
}

fn read(main: MainThreadMarker) -> Vec<Screen> {
    let screens = NSScreen::screens(main);
    let height = screens.firstObject().map_or(0.0, |screen| screen.frame().size.height);
    let number = NSString::from_str("NSScreenNumber");
    screens
        .iter()
        .map(|screen| {
            let id = screen
                .deviceDescription()
                .objectForKey(&number)
                .and_then(|id| id.downcast::<NSNumber>().ok())
                .map_or(0, |id| id.as_u32());
            Screen {
                id,
                name: screen.localizedName().to_string(),
                frame: flip(screen.frame(), height),
                visible: flip(screen.visibleFrame(), height),
                scale: screen.backingScaleFactor(),
                built_in: CGDisplayIsBuiltin(id),
            }
        })
        .collect()
}

/// AppKit counts up from the bottom of the first display.
fn flip(rect: CGRect, height: f64) -> Rect {
    Rect {
        x: rect.origin.x,
        y: height - rect.origin.y - rect.size.height,
        width: rect.size.width,
        height: rect.size.height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_core_foundation::{CGPoint, CGSize};

    #[test]
    fn a_display_above_the_first_has_negative_top() {
        let rect = CGRect { origin: CGPoint { x: 100.0, y: 900.0 }, size: CGSize { width: 1920.0, height: 1080.0 } };
        assert_eq!(flip(rect, 900.0), Rect { x: 100.0, y: -1080.0, width: 1920.0, height: 1080.0 });
    }
}
