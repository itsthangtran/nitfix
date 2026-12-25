//! Posts input events. Everything posted here is marked, so the shared tap lets it through
//! without showing it to filters.

use crate::tap::implies_function;
use nitfix_core::{Key, Mods, MouseButton, Synth};
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
use objc2_core_foundation::{CFRetained, CGPoint};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventFlags, CGEventTapLocation, CGEventType, CGMouseButton, CGScrollEventUnit,
};

pub(crate) const MAGIC: i64 = 0x4E49_5446_4958;

pub fn post(events: &[Synth]) {
    events.iter().flat_map(build).for_each(|event| send(&event));
}

/// Posts keys to one app, also while another one has the keyboard.
pub fn post_to(pid: i32, events: &[Synth]) {
    events.iter().flat_map(build).for_each(|event| CGEvent::post_to_pid(pid, Some(&event)));
}

/// Types text through the focused app, whatever the keyboard layout.
pub fn text(text: &str) {
    let mut units = [0u16; 2];
    for character in text.chars() {
        let units = character.encode_utf16(&mut units);
        for down in [true, false] {
            if let Some(event) = CGEvent::new_keyboard_event(None, 0, down) {
                unsafe { CGEvent::keyboard_set_unicode_string(Some(&event), units.len() as _, units.as_ptr()) };
                CGEvent::set_flags(Some(&event), CGEventFlags(0));
                send(&mark(event));
            }
        }
    }
}

/// Presses a media key by its `NX_KEYTYPE` code, for example 16 for play and pause.
pub fn media_key(code: u8) {
    [true, false].iter().filter_map(|down| media_event(code, *down)).for_each(|event| send(&event));
}

/// Scrolls by points at the pointer. Positive `dy` scrolls toward the top.
pub fn scroll(dx: i32, dy: i32) {
    if let Some(event) = CGEvent::new_scroll_wheel_event2(None, CGScrollEventUnit::Pixel, 2, dy, dx, 0) {
        send(&mark(event));
    }
}

pub fn move_pointer((x, y): (f64, f64)) {
    if let Some(event) = CGEvent::new_mouse_event(None, CGEventType::MouseMoved, CGPoint { x, y }, CGMouseButton::Left)
    {
        send(&mark(event));
    }
}

/// Global position of the pointer.
pub fn pointer() -> (f64, f64) {
    let point = CGEvent::location(CGEvent::new(None).as_deref());
    (point.x, point.y)
}

fn send(event: &CGEvent) {
    CGEvent::post(CGEventTapLocation::SessionEventTap, Some(event));
}

fn mark(event: CFRetained<CGEvent>) -> CFRetained<CGEvent> {
    CGEvent::set_integer_value_field(Some(&event), CGEventField::EventSourceUserData, MAGIC);
    event
}

pub(crate) fn build(event: &Synth) -> Vec<CFRetained<CGEvent>> {
    match event {
        Synth::KeyTap { key, mods } => {
            key_event(*key, *mods, true).into_iter().chain(key_event(*key, *mods, false)).collect()
        }
        Synth::KeyDown { key, mods } => key_event(*key, *mods, true).into_iter().collect(),
        Synth::KeyUp { key, mods } => key_event(*key, *mods, false).into_iter().collect(),
        Synth::Click { button, at, mods } => {
            [true, false].iter().filter_map(|down| mouse_event(*button, *at, *mods, *down)).collect()
        }
        Synth::Press { button, at } => mouse_event(*button, *at, Mods::default(), true).into_iter().collect(),
        Synth::Release { button, at, mods } => mouse_event(*button, *at, *mods, false).into_iter().collect(),
    }
}

fn encode_mods(mods: Mods) -> CGEventFlags {
    [
        (mods.command, CGEventFlags::MaskCommand),
        (mods.shift, CGEventFlags::MaskShift),
        (mods.option, CGEventFlags::MaskAlternate),
        (mods.control, CGEventFlags::MaskControl),
        (mods.function, CGEventFlags::MaskSecondaryFn),
    ]
    .into_iter()
    .filter(|(on, _)| *on)
    .fold(CGEventFlags(0), |flags, (_, flag)| flags | flag)
}

fn key_event(key: Key, mods: Mods, down: bool) -> Option<CFRetained<CGEvent>> {
    let event = CGEvent::new_keyboard_event(None, key.0, down)?;
    let mut flags = encode_mods(mods);
    if implies_function(key) {
        flags |= CGEventFlags::MaskSecondaryFn;
    }
    if matches!(key.0, 123..=126) {
        flags |= CGEventFlags::MaskNumericPad;
    }
    CGEvent::set_flags(Some(&event), flags);
    Some(mark(event))
}

fn mouse_event(button: MouseButton, (x, y): (f64, f64), mods: Mods, down: bool) -> Option<CFRetained<CGEvent>> {
    let (number, press, release) = match button {
        MouseButton::Left => (0, CGEventType::LeftMouseDown, CGEventType::LeftMouseUp),
        MouseButton::Right => (1, CGEventType::RightMouseDown, CGEventType::RightMouseUp),
        MouseButton::Middle => (2, CGEventType::OtherMouseDown, CGEventType::OtherMouseUp),
        MouseButton::Other(number) => (u32::from(number), CGEventType::OtherMouseDown, CGEventType::OtherMouseUp),
    };
    let event =
        CGEvent::new_mouse_event(None, if down { press } else { release }, CGPoint { x, y }, CGMouseButton(number))?;
    CGEvent::set_integer_value_field(Some(&event), CGEventField::MouseEventButtonNumber, i64::from(number));
    CGEvent::set_integer_value_field(Some(&event), CGEventField::MouseEventClickState, 1);
    CGEvent::set_flags(Some(&event), encode_mods(mods));
    Some(mark(event))
}

pub(crate) fn media_event(code: u8, down: bool) -> Option<CFRetained<CGEvent>> {
    let state: isize = if down { 0x0A } else { 0x0B };
    let event = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
        NSEventType::SystemDefined,
        CGPoint { x: 0.0, y: 0.0 },
        NSEventModifierFlags(0),
        0.0,
        0,
        None,
        8,
        (isize::from(code) << 16) | (state << 8),
        -1,
    )?;
    Some(mark(event.CGEvent()?.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_release_carries_its_modifiers() {
        let release = |mods| build(&Synth::Release { button: MouseButton::Left, at: (1.0, 2.0), mods });
        let events = release(Mods { command: true, ..Mods::default() });
        assert_eq!(events.len(), 1);
        assert!(CGEvent::flags(Some(&events[0])).contains(CGEventFlags::MaskCommand));
        assert!(!CGEvent::flags(Some(&release(Mods::default())[0])).contains(CGEventFlags::MaskCommand));
    }
}
