//! Mission Control and App Exposé, which macOS 27 draws in the WindowManager process.

use crate::{Rect, apps, ax, main_thread, spaces};
use anyhow::{Result, anyhow, bail};
use objc2_application_services::{AXError, AXUIElement, AXValue, AXValueType};
use objc2_core_foundation::{CFArray, CFNumber, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize};
use std::{
    ffi::c_void,
    ptr::{self, NonNull},
    sync::{
        Arc, Mutex, Once,
        atomic::{AtomicU64, Ordering},
    },
};

const WINDOW_MANAGER: &str = "com.apple.WindowManager";
/// Seconds an accessibility request may take.
const TIMEOUT: f32 = 0.5;

#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    pub id: u32,
    pub bundle: String,
    pub frame: Rect,
}

/// A thumbnail in the Spaces bar.
#[derive(Clone, Debug, PartialEq)]
pub struct Space {
    pub display: u32,
    /// Position in the bar of its display.
    pub index: usize,
    pub title: String,
    pub frame: Rect,
    pub removable: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Overview {
    #[default]
    Closed,
    MissionControl {
        windows: Vec<Window>,
        spaces: Vec<Space>,
    },
    /// The windows of one app.
    AppExpose {
        windows: Vec<Window>,
    },
}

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

fn number(element: &AXUIElement, name: &'static str) -> Option<i64> {
    attribute(element, name)?.downcast_ref::<CFNumber>()?.as_i64()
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

fn actions(element: &AXUIElement) -> Vec<String> {
    let mut names: *const CFArray = ptr::null();
    let status = unsafe { element.copy_action_names(NonNull::from(&mut names)) };
    let Some(names) = NonNull::new(names.cast_mut()).filter(|_| status == AXError::Success) else { return Vec::new() };
    let names: CFRetained<CFArray<CFString>> = unsafe { CFRetained::from_raw(names.cast()) };
    names.iter().map(|name| name.to_string()).collect()
}

fn displays() -> Vec<Raw> {
    apps::find(WINDOW_MANAGER).first().map(|manager| children(&app(manager.pid))).unwrap_or_default()
}

/// The Spaces list inside one `mc.display` element.
fn space_buttons(display: &AXUIElement) -> Vec<Raw> {
    children(display)
        .iter()
        .find(|child| text(child, "AXIdentifier").as_deref() == Some("mc.spaces"))
        .and_then(|bar| {
            children(bar).into_iter().find(|child| text(child, "AXIdentifier").as_deref() == Some("mc.spaces.list"))
        })
        .map(|list| children(&list))
        .unwrap_or_default()
}

/// macOS reports the center of a Space thumbnail as its origin.
fn thumbnail_frame(raw: Rect) -> Rect {
    Rect { x: raw.x - raw.width / 2.0, y: raw.y - raw.height / 2.0, ..raw }
}

/// What the overview shows now. Takes a few milliseconds.
pub fn read() -> Overview {
    let (mut windows, mut spaces, mut expose) = (Vec::new(), Vec::new(), false);
    let displays = displays();
    if displays.is_empty() {
        return Overview::Closed;
    }
    for display in &displays {
        expose |= text(display, "AXIdentifier").is_some_and(|id| id.starts_with("appexpose"));
        let id = number(display, "AXDisplayID").unwrap_or_default() as u32;
        for child in children(display) {
            let Some(window) = number(&child, "wid") else { continue };
            let bundle = text(&child, "AXIdentifier").unwrap_or_default();
            // For example `com.apple.Terminal.space.1`.
            let bundle = bundle.rsplit_once(".space.").map_or(bundle.as_str(), |(bundle, _)| bundle).to_owned();
            let Some(frame) = frame(&child) else { continue };
            windows.push(Window { id: window as u32, bundle, frame });
        }
        for (index, button) in space_buttons(display).iter().enumerate() {
            let Some(raw) = frame(button) else { continue };
            spaces.push(Space {
                display: id,
                index,
                title: text(button, "AXTitle").unwrap_or_default(),
                frame: thumbnail_frame(raw),
                removable: actions(button).iter().any(|action| action == "AXRemoveDesktop"),
            });
        }
    }
    if expose { Overview::AppExpose { windows } } else { Overview::MissionControl { windows, spaces } }
}

/// Leaves Mission Control with this window in front.
pub fn select(window: u32) -> Result<()> {
    displays()
        .iter()
        .flat_map(|display| children(display))
        .find(|child| number(child, "wid") == Some(i64::from(window)))
        .ok_or_else(|| anyhow!("The window is no longer shown"))
        .and_then(|child| perform(&child, "AXPress"))
}

/// Its windows move to a neighbouring Space.
pub fn remove(space: &Space) -> Result<()> {
    let button = displays()
        .iter()
        .filter(|display| number(display, "AXDisplayID").unwrap_or_default() as u32 == space.display)
        .find_map(|display| space_buttons(display).into_iter().nth(space.index))
        .filter(|button| text(button, "AXTitle").unwrap_or_default() == space.title)
        .ok_or_else(|| anyhow!("The Space is no longer shown"))?;
    perform(&button, "AXRemoveDesktop")
}

/// Moves all windows aside, or back when they already are.
pub fn toggle_desktop() -> Result<()> {
    let send: unsafe extern "C" fn(*const CFString, i32) -> i32 =
        unsafe { spaces::function(None, c"CoreDockSendNotification")? };
    match unsafe { send(&*CFString::from_static_str("com.apple.showdesktop.awake"), 0) } {
        0 => Ok(()),
        code => bail!("The desktop could not be shown ({code})"),
    }
}

type Listener = Arc<dyn Fn() + Send + Sync>;
static LISTENERS: Mutex<Vec<(u64, Listener)>> = Mutex::new(Vec::new());

/// Stops when dropped.
pub struct Watch(u64);

/// `on_change` runs on the main thread when Mission Control or App Exposé opens, closes or
/// switches. [`read`] tells which; its answer follows the event by a few milliseconds.
pub fn watch(on_change: impl Fn() + Send + Sync + 'static) -> Result<Watch> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    static REGISTER: Once = Once::new();
    const EXPOSE_CHANGED: u32 = 1508;
    let mut result = Ok(());
    if !REGISTER.is_completed() {
        result = main_thread::call(|| spaces::on_server_event(EXPOSE_CHANGED, on_event))?;
        if result.is_ok() {
            REGISTER.call_once(|| {});
        }
    }
    result?;
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    LISTENERS.lock().map_err(|_| anyhow!("Mission Control cannot be watched"))?.push((id, Arc::new(on_change)));
    Ok(Watch(id))
}

impl Drop for Watch {
    fn drop(&mut self) {
        if let Ok(mut listeners) = LISTENERS.lock() {
            listeners.retain(|(id, _)| *id != self.0);
        }
    }
}

unsafe extern "C" fn on_event(_event: u32, _data: *mut c_void, _length: usize, _context: *mut c_void) {
    let listeners: Vec<Listener> = LISTENERS
        .lock()
        .map(|listeners| listeners.iter().map(|(_, listener)| listener.clone()).collect())
        .unwrap_or_default();
    listeners.iter().for_each(|listener| listener());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumbnails_are_measured_from_their_center() {
        let raw = Rect { x: 512.0, y: 78.0, width: 150.0, height: 129.0 };
        assert_eq!(thumbnail_frame(raw), Rect { x: 437.0, y: 13.5, width: 150.0, height: 129.0 });
    }
}
