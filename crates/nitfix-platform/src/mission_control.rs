//! Raw accessibility calls, for the attributes and value types [`ax`] does not read.

use crate::{Rect, ax};
use anyhow::{Result, bail};
use objc2_application_services::{AXError, AXUIElement, AXValue, AXValueType};
use objc2_core_foundation::{CFArray, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize};
use std::ptr::{self, NonNull};

/// Seconds an accessibility request may take.
const TIMEOUT: f32 = 0.5;

pub(crate) type Raw = CFRetained<AXUIElement>;

pub(crate) fn app(pid: i32) -> Raw {
    let app = unsafe { AXUIElement::new_application(pid) };
    unsafe { app.set_messaging_timeout(TIMEOUT) };
    app
}

pub(crate) fn attribute(element: &AXUIElement, name: &'static str) -> Option<CFRetained<CFType>> {
    let mut value: *const CFType = ptr::null();
    let status = unsafe { element.copy_attribute_value(&CFString::from_static_str(name), NonNull::from(&mut value)) };
    if status != AXError::Success {
        return None;
    }
    NonNull::new(value.cast_mut()).map(|value| unsafe { CFRetained::from_raw(value) })
}

pub(crate) fn children(element: &AXUIElement) -> Vec<Raw> {
    let Some(array) = attribute(element, "AXChildren").and_then(|value| value.downcast::<CFArray>().ok()) else {
        return Vec::new();
    };
    let array: CFRetained<CFArray<CFType>> = unsafe { CFRetained::cast_unchecked(array) };
    array.iter().filter_map(|child| child.downcast::<AXUIElement>().ok()).collect()
}

pub(crate) fn text(element: &AXUIElement, name: &'static str) -> Option<String> {
    Some(attribute(element, name)?.downcast_ref::<CFString>()?.to_string())
}

fn unpack<T: Default>(element: &AXUIElement, name: &'static str, kind: AXValueType) -> Option<T> {
    let value = attribute(element, name)?;
    let mut out = T::default();
    unsafe { value.downcast_ref::<AXValue>()?.value(kind, NonNull::from(&mut out).cast()) }.then_some(out)
}

pub(crate) fn frame(element: &AXUIElement) -> Option<Rect> {
    if let Some(rect) = unpack::<CGRect>(element, "AXFrame", AXValueType::CGRect) {
        return Some(Rect { x: rect.origin.x, y: rect.origin.y, width: rect.size.width, height: rect.size.height });
    }
    let origin: CGPoint = unpack(element, "AXPosition", AXValueType::CGPoint)?;
    let size: CGSize = unpack(element, "AXSize", AXValueType::CGSize)?;
    Some(Rect { x: origin.x, y: origin.y, width: size.width, height: size.height })
}

pub(crate) fn perform(element: &AXUIElement, action: &str) -> Result<()> {
    match unsafe { element.perform_action(&CFString::from_str(action)) } {
        AXError::Success => Ok(()),
        AXError::APIDisabled => Err(ax::Error::NotAllowed.into()),
        AXError::InvalidUIElement => Err(ax::Error::Gone.into()),
        // The action ran, but the reply came late.
        AXError::CannotComplete => Ok(()),
        other => bail!("The {action} action failed ({})", other.0),
    }
}
