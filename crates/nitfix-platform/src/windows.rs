//! Windows of every app, from the window server. Needs no permission except for titles, which
//! need Screen Recording. To move or close a window use [`crate::ax`].

use crate::Rect;
use objc2_core_foundation::{CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGRect};
use objc2_core_graphics::{
    CGRectMakeWithDictionaryRepresentation, CGWindowListCopyWindowInfo, CGWindowListOption, kCGWindowAlpha,
    kCGWindowBounds, kCGWindowIsOnscreen, kCGWindowLayer, kCGWindowName, kCGWindowNumber, kCGWindowOwnerName,
    kCGWindowOwnerPID,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    pub id: u32,
    pub pid: i32,
    pub owner: String,
    pub title: Option<String>,
    pub bounds: Rect,
    /// 0 for normal windows.
    pub layer: i32,
    pub alpha: f64,
    pub on_screen: bool,
}

/// Visible windows on the current spaces, front to back.
pub fn on_screen() -> Vec<Window> {
    list(CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements)
}

/// Every window, also hidden, minimized and on other spaces. Order has no meaning.
pub fn all() -> Vec<Window> {
    list(CGWindowListOption::OptionAll | CGWindowListOption::ExcludeDesktopElements)
}

fn list(options: CGWindowListOption) -> Vec<Window> {
    let Some(array) = CGWindowListCopyWindowInfo(options, 0) else { return Vec::new() };
    // SAFETY: CGWindow.h promises an array of dictionaries with the string keys it names. Every value
    // is a CF object, whose type `parse` checks.
    let array: CFRetained<objc2_core_foundation::CFArray<CFDictionary<CFString, CFType>>> =
        unsafe { CFRetained::cast_unchecked(array) };
    array.iter().filter_map(|entry| parse(&entry)).collect()
}

fn parse(entry: &CFDictionary<CFString, CFType>) -> Option<Window> {
    let number = |key: &CFString| entry.get(key)?.downcast_ref::<CFNumber>()?.as_f64();
    let string = |key: &CFString| Some(entry.get(key)?.downcast_ref::<CFString>()?.to_string());
    // SAFETY: The keys are constants that CoreGraphics sets before our code runs and never changes.
    // `bounds` is the local rectangle that the one call here fills, from a checked dictionary.
    unsafe {
        let mut bounds = CGRect::default();
        let dictionary = entry.get(kCGWindowBounds)?;
        if !CGRectMakeWithDictionaryRepresentation(Some(dictionary.downcast_ref::<CFDictionary>()?), &mut bounds) {
            return None;
        }
        Some(Window {
            id: number(kCGWindowNumber)? as u32,
            pid: number(kCGWindowOwnerPID)? as i32,
            owner: string(kCGWindowOwnerName).unwrap_or_default(),
            title: string(kCGWindowName).filter(|title| !title.is_empty()),
            bounds: Rect {
                x: bounds.origin.x,
                y: bounds.origin.y,
                width: bounds.size.width,
                height: bounds.size.height,
            },
            layer: number(kCGWindowLayer).unwrap_or_default() as i32,
            alpha: number(kCGWindowAlpha).unwrap_or(1.0),
            on_screen: entry
                .get(kCGWindowIsOnscreen)
                .is_some_and(|value| value.downcast_ref::<CFBoolean>().is_some_and(CFBoolean::as_bool)),
        })
    }
}
