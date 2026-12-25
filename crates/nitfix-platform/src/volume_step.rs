//! Presses the volume, brightness and backlight keys, so macOS makes the change and shows its own
//! indicator.

use crate::synth;
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
use objc2_core_foundation::CGPoint;
use objc2_core_graphics::{CGEvent, CGEventField, CGEventTapLocation};

pub const VOLUME_UP: u8 = 0;
pub const VOLUME_DOWN: u8 = 1;
pub const BRIGHTNESS_UP: u8 = 2;
pub const BRIGHTNESS_DOWN: u8 = 3;
pub const BACKLIGHT_UP: u8 = 21;
pub const BACKLIGHT_DOWN: u8 = 22;

const SUBTYPE: i16 = 8;

/// Presses a key by its `NX_KEYTYPE` code. `quarter` moves a quarter of a normal step, as
/// Option+Shift does. The shared tap lets these events through.
pub fn press(code: u8, quarter: bool) {
    let flags =
        if quarter { NSEventModifierFlags::Shift | NSEventModifierFlags::Option } else { NSEventModifierFlags(0) };
    for state in [0x0A, 0x0B] {
        let event =
            NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
                NSEventType::SystemDefined,
                CGPoint { x: 0.0, y: 0.0 },
                flags,
                0.0,
                0,
                None,
                SUBTYPE,
                (isize::from(code) << 16) | (state << 8),
                -1,
            );
        if let Some(event) = event.and_then(|event| event.CGEvent()) {
            CGEvent::set_integer_value_field(Some(&event), CGEventField::EventSourceUserData, synth::MAGIC);
            CGEvent::post(CGEventTapLocation::SessionEventTap, Some(&event));
        }
    }
}
