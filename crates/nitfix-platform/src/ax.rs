//! Accessibility elements. Every call needs the Accessibility permission and can block for up to
//! the element's timeout when the target app hangs, so never call this from an `InputFilter`.

use crate::{Rect, main_thread, main_thread::AssertSend, private};
use nitfix_core::Permission;
use objc2_application_services::{AXError, AXObserver, AXUIElement, AXValue, AXValueType};
use objc2_core_foundation::{
    CFArray, CFBoolean, CFNumber, CFRange, CFRetained, CFRunLoop, CFString, CFType, CFURL, CGPoint, CGRect, CGSize,
    kCFRunLoopCommonModes,
};
use objc2_foundation::NSURL;
use std::{ffi::c_void, fmt, mem::MaybeUninit, path::PathBuf, ptr, ptr::NonNull, sync::OnceLock, time::Duration};

const DEFAULT_TIMEOUT: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The Accessibility permission is missing.
    NotAllowed,
    /// The attribute exists but has no value, for example no focused window.
    NoValue,
    /// The element has no such attribute, action or notification.
    Unsupported,
    /// The app did not answer in time.
    Timeout,
    /// The element is gone.
    Gone,
    /// The value has another type than the one asked for.
    WrongType,
    Failed(i32),
}

impl Error {
    pub fn permission(self) -> Option<Permission> {
        (self == Self::NotAllowed).then_some(Permission::Accessibility)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAllowed => out.write_str("Accessibility permission is missing"),
            Self::NoValue => out.write_str("The accessibility value is empty"),
            Self::Unsupported => out.write_str("The app does not support this accessibility request"),
            Self::Timeout => out.write_str("The app did not respond"),
            Self::Gone => out.write_str("The interface element no longer exists"),
            Self::WrongType => out.write_str("The accessibility value has an unexpected type"),
            Self::Failed(code) => write!(out, "Accessibility request failed ({code})"),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

fn status(error: AXError) -> Result<()> {
    Err(match error {
        AXError::Success => return Ok(()),
        AXError::APIDisabled => Error::NotAllowed,
        AXError::NoValue => Error::NoValue,
        AXError::AttributeUnsupported
        | AXError::ActionUnsupported
        | AXError::NotificationUnsupported
        | AXError::NotImplemented => Error::Unsupported,
        AXError::CannotComplete => Error::Timeout,
        AXError::InvalidUIElement => Error::Gone,
        other => Error::Failed(other.0),
    })
}

/// `T` must be the C type `kind` names.
fn copy<T: Copy>(value: &CFType, kind: AXValueType) -> Result<T> {
    let value = value.downcast_ref::<AXValue>().ok_or(Error::WrongType)?;
    let mut out = MaybeUninit::<T>::uninit();
    if unsafe { value.value(kind, NonNull::from(&mut out).cast()) } {
        Ok(unsafe { out.assume_init() })
    } else {
        Err(Error::WrongType)
    }
}

#[derive(Clone, PartialEq)]
pub struct Element(CFRetained<AXUIElement>);

// AXUIElement is an immutable reference; its calls are messages that any thread may send.
unsafe impl Send for Element {}

impl Element {
    fn wrap(raw: CFRetained<AXUIElement>) -> Self {
        Self(raw).with_timeout(DEFAULT_TIMEOUT)
    }

    pub fn app(pid: i32) -> Self {
        Self::wrap(unsafe { AXUIElement::new_application(pid) })
    }

    /// Timeout for messages to this element. Elements read from it start at 500 ms again.
    pub fn with_timeout(self, timeout: Duration) -> Self {
        unsafe { self.0.set_messaging_timeout(timeout.as_secs_f32()) };
        self
    }

    /// The deepest element at a global point, in any app.
    pub fn at_position((x, y): (f64, f64)) -> Result<Self> {
        let system = Self::wrap(unsafe { AXUIElement::new_system_wide() });
        let mut found: *const AXUIElement = ptr::null();
        status(unsafe { system.0.copy_element_at_position(x as f32, y as f32, NonNull::from(&mut found)) })?;
        let found = NonNull::new(found.cast_mut()).ok_or(Error::NoValue)?;
        Ok(Self::wrap(unsafe { CFRetained::from_raw(found) }))
    }

    pub fn pid(&self) -> Result<i32> {
        let mut pid = 0;
        status(unsafe { self.0.pid(NonNull::from(&mut pid)) })?;
        Ok(pid)
    }

    pub fn focused_window(&self) -> Result<Self> {
        self.element("AXFocusedWindow")
    }

    pub fn windows(&self) -> Result<Vec<Self>> {
        self.elements("AXWindows")
    }

    /// The window server id, as used by [`crate::windows`].
    pub fn window_id(&self) -> Result<u32> {
        type GetWindow = unsafe extern "C" fn(*const AXUIElement, *mut u32) -> i32;
        static GET_WINDOW: OnceLock<Option<GetWindow>> = OnceLock::new();
        let get = GET_WINDOW.get_or_init(|| {
            let symbol = private::symbol(None, c"_AXUIElementGetWindow").ok()?;
            Some(unsafe { std::mem::transmute::<NonNull<c_void>, GetWindow>(symbol) })
        });
        let mut id = 0;
        status(AXError(unsafe { get.ok_or(Error::Unsupported)?(CFRetained::as_ptr(&self.0).as_ptr(), &mut id) }))?;
        Ok(id)
    }

    fn get(&self, name: &str) -> Result<CFRetained<CFType>> {
        let mut value: *const CFType = ptr::null();
        status(unsafe { self.0.copy_attribute_value(&CFString::from_str(name), NonNull::from(&mut value)) })?;
        let value = NonNull::new(value.cast_mut()).ok_or(Error::NoValue)?;
        Ok(unsafe { CFRetained::from_raw(value) })
    }

    fn set(&self, name: &str, value: &CFType) -> Result<()> {
        status(unsafe { self.0.set_attribute_value(&CFString::from_str(name), value) })
    }

    pub fn string(&self, name: &str) -> Result<String> {
        self.get(name)?.downcast_ref::<CFString>().map(ToString::to_string).ok_or(Error::WrongType)
    }

    pub fn flag(&self, name: &str) -> Result<bool> {
        self.get(name)?.downcast_ref::<CFBoolean>().map(CFBoolean::as_bool).ok_or(Error::WrongType)
    }

    pub fn path(&self, name: &str) -> Result<PathBuf> {
        let url = self.get(name)?.downcast::<CFURL>().map_err(|_| Error::WrongType)?;
        let url: &NSURL = url.as_ref();
        url.to_file_path().ok_or(Error::WrongType)
    }

    pub fn number(&self, name: &str) -> Result<f64> {
        self.get(name)?.downcast_ref::<CFNumber>().and_then(CFNumber::as_f64).ok_or(Error::WrongType)
    }

    pub fn point(&self, name: &str) -> Result<(f64, f64)> {
        let point: CGPoint = self.unpack(name, AXValueType::CGPoint)?;
        Ok((point.x, point.y))
    }

    pub fn size(&self, name: &str) -> Result<(f64, f64)> {
        let size: CGSize = self.unpack(name, AXValueType::CGSize)?;
        Ok((size.width, size.height))
    }

    pub fn element(&self, name: &str) -> Result<Self> {
        self.get(name)?.downcast::<AXUIElement>().map(Self::wrap).map_err(|_| Error::WrongType)
    }

    pub fn elements(&self, name: &str) -> Result<Vec<Self>> {
        let array = self.get(name)?.downcast::<CFArray>().map_err(|_| Error::WrongType)?;
        let array: CFRetained<CFArray<CFType>> = unsafe { CFRetained::cast_unchecked(array) };
        array.iter().map(|item| item.downcast::<AXUIElement>().map(Self::wrap).map_err(|_| Error::WrongType)).collect()
    }

    pub fn range(&self, name: &str) -> Result<CFRange> {
        let value = self.get(name)?;
        copy(&value, AXValueType::CFRange)
    }

    /// The text nearest to a global point, in an element with text.
    pub fn range_at(&self, (x, y): (f64, f64)) -> Result<CFRange> {
        let mut point = CGPoint { x, y };
        let point = unsafe { AXValue::new(AXValueType::CGPoint, NonNull::from(&mut point).cast()) };
        let point = point.ok_or(Error::WrongType)?;
        let range = self.ask("AXRangeForPosition", &point)?;
        copy(&range, AXValueType::CFRange)
    }

    /// Where a part of the text is on the screen.
    pub fn bounds(&self, mut range: CFRange) -> Result<Rect> {
        let range = unsafe { AXValue::new(AXValueType::CFRange, NonNull::from(&mut range).cast()) };
        let range = range.ok_or(Error::WrongType)?;
        let frame = self.ask("AXBoundsForRange", &range)?;
        let frame: CGRect = copy(&frame, AXValueType::CGRect)?;
        Ok(Rect { x: frame.origin.x, y: frame.origin.y, width: frame.size.width, height: frame.size.height })
    }

    fn ask(&self, name: &str, about: &CFType) -> Result<CFRetained<CFType>> {
        let mut value: *const CFType = ptr::null();
        let name = CFString::from_str(name);
        status(unsafe { self.0.copy_parameterized_attribute_value(&name, about, NonNull::from(&mut value)) })?;
        let value = NonNull::new(value.cast_mut()).ok_or(Error::NoValue)?;
        Ok(unsafe { CFRetained::from_raw(value) })
    }

    pub fn frame(&self) -> Result<Rect> {
        let (x, y) = self.point("AXPosition")?;
        let (width, height) = self.size("AXSize")?;
        Ok(Rect { x, y, width, height })
    }

    pub fn set_string(&self, name: &str, value: &str) -> Result<()> {
        self.set(name, &CFString::from_str(value))
    }

    pub fn set_flag(&self, name: &str, value: bool) -> Result<()> {
        self.set(name, CFBoolean::new(value))
    }

    pub fn set_point(&self, name: &str, (x, y): (f64, f64)) -> Result<()> {
        self.pack(name, AXValueType::CGPoint, CGPoint { x, y })
    }

    pub fn set_size(&self, name: &str, (width, height): (f64, f64)) -> Result<()> {
        self.pack(name, AXValueType::CGSize, CGSize { width, height })
    }

    pub fn set_element(&self, name: &str, value: &Self) -> Result<()> {
        self.set(name, &value.0)
    }

    pub fn set_elements(&self, name: &str, values: &[Self]) -> Result<()> {
        let values: Vec<&AXUIElement> = values.iter().map(|value| &*value.0).collect();
        self.set(name, CFArray::from_objects(&values).as_opaque())
    }

    /// Moves and resizes a window. The size is set twice because an app may clamp it to the
    /// screen the window is leaving.
    pub fn set_frame(&self, frame: Rect) -> Result<()> {
        let size = (frame.width, frame.height);
        self.set_size("AXSize", size)?;
        self.set_point("AXPosition", (frame.x, frame.y))?;
        self.set_size("AXSize", size)
    }

    pub fn is_settable(&self, name: &str) -> Result<bool> {
        let mut settable = 0;
        status(unsafe { self.0.is_attribute_settable(&CFString::from_str(name), NonNull::from(&mut settable)) })?;
        Ok(settable != 0)
    }

    pub fn actions(&self) -> Result<Vec<String>> {
        let mut names: *const CFArray = ptr::null();
        status(unsafe { self.0.copy_action_names(NonNull::from(&mut names)) })?;
        let names = NonNull::new(names.cast_mut()).ok_or(Error::NoValue)?;
        let names: CFRetained<CFArray<CFString>> = unsafe { CFRetained::from_raw(names.cast()) };
        Ok(names.iter().map(|name| name.to_string()).collect())
    }

    /// For example `AXPress` or `AXRaise`.
    pub fn perform(&self, action: &str) -> Result<()> {
        status(unsafe { self.0.perform_action(&CFString::from_str(action)) })
    }

    /// `T` must be the C type `kind` names.
    fn unpack<T: Copy>(&self, name: &str, kind: AXValueType) -> Result<T> {
        let value = self.get(name)?;
        copy(&value, kind)
    }

    fn pack<T>(&self, name: &str, kind: AXValueType, mut value: T) -> Result<()> {
        let value = unsafe { AXValue::new(kind, NonNull::from(&mut value).cast()) }.ok_or(Error::WrongType)?;
        self.set(name, &value)
    }
}

type Callback = Box<dyn Fn(Element, &str) + Send>;

struct Watch {
    observer: CFRetained<AXObserver>,
    callback: *mut Callback,
}

/// Watches one app. Stops when dropped.
pub struct Observer {
    watch: Option<AssertSend<Watch>>,
    pid: i32,
}

impl Observer {
    /// `callback` gets the element and the notification name on the main thread; hand the work
    /// to the engine with a `Host::poster`.
    pub fn new(pid: i32, callback: impl Fn(Element, &str) + Send + 'static) -> Result<Self> {
        let mut observer: *mut AXObserver = ptr::null_mut();
        status(unsafe { AXObserver::create(pid, Some(on_notification), NonNull::from(&mut observer)) })?;
        let observer = unsafe { CFRetained::from_raw(NonNull::new(observer).ok_or(Error::NoValue)?) };
        if let Some(main) = CFRunLoop::main() {
            main.add_source(Some(&*unsafe { observer.run_loop_source() }), unsafe { kCFRunLoopCommonModes });
        }
        let callback: Callback = Box::new(callback);
        let watch = Watch { observer, callback: Box::into_raw(Box::new(callback)) };
        Ok(Self { watch: Some(unsafe { AssertSend::new(watch) }), pid })
    }

    /// Adds a notification such as `AXWindowCreated` on the app, or on one of its elements.
    pub fn add(&self, element: Option<&Element>, notification: &str) -> Result<()> {
        let app;
        let element = match element {
            Some(element) => element,
            None => {
                app = Element::app(self.pid);
                &app
            }
        };
        let Some(watch) = self.watch.as_ref().map(AssertSend::get) else { return Err(Error::Gone) };
        match status(unsafe {
            watch.observer.add_notification(&element.0, &CFString::from_str(notification), watch.callback.cast())
        }) {
            Err(Error::Failed(code)) if code == AXError::NotificationAlreadyRegistered.0 => Ok(()),
            result => result,
        }
    }
}

impl Drop for Observer {
    fn drop(&mut self) {
        let Some(watch) = self.watch.take() else { return };
        // Callbacks run on the main thread, so only there is it certain that none is running.
        main_thread::run(move || {
            let watch = watch.into_inner();
            if let Some(main) = CFRunLoop::main() {
                main.remove_source(Some(&*unsafe { watch.observer.run_loop_source() }), unsafe {
                    kCFRunLoopCommonModes
                });
            }
            drop(watch.observer);
            drop(unsafe { Box::from_raw(watch.callback) });
        });
    }
}

unsafe extern "C-unwind" fn on_notification(
    _observer: NonNull<AXObserver>,
    element: NonNull<AXUIElement>,
    notification: NonNull<CFString>,
    callback: *mut c_void,
) {
    let callback = unsafe { &*callback.cast::<Callback>() };
    let element = Element::wrap(unsafe { CFRetained::retain(element) });
    callback(element, &unsafe { notification.as_ref() }.to_string());
}
