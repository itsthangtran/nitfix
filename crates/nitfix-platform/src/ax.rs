//! Accessibility elements. Every call needs the Accessibility permission and can block for up to
//! the element's timeout when the target app hangs, so never call this from an `InputFilter`.

use crate::{Rect, main_thread, main_thread::AssertSend, private};
use objc2_application_services::{AXError, AXObserver, AXUIElement, AXValue, AXValueType};
use objc2_core_foundation::{
    CFArray, CFBoolean, CFRetained, CFRunLoop, CFString, CFType, CFURL, CGPoint, CGSize, kCFRunLoopCommonModes,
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
    // SAFETY: The value is written only if it is of `kind`, whose C type is `T`: `point` and `size`
    // are the only ones who choose the pair, so `out` has the right size and alignment.
    if unsafe { value.value(kind, NonNull::from(&mut out).cast()) } {
        // SAFETY: True means that all of `out` was written.
        Ok(unsafe { out.assume_init() })
    } else {
        Err(Error::WrongType)
    }
}

#[derive(Clone, PartialEq)]
pub struct Element(CFRetained<AXUIElement>);

// SAFETY: An AXUIElement names a process and an element in it, which never change, CoreFoundation
// counts references atomically, and its calls are messages to that process. The timeout is the only
// thing we change, before the element is shared, or in a callback on the thread that delivers it.
// Not settled: Apple documents no thread rule for it, and clones on two threads share one object.
unsafe impl Send for Element {}

impl Element {
    fn wrap(raw: CFRetained<AXUIElement>) -> Self {
        Self(raw).with_timeout(DEFAULT_TIMEOUT)
    }

    pub fn app(pid: i32) -> Self {
        // SAFETY: Takes any number. For a process that does not exist the later calls fail.
        Self::wrap(unsafe { AXUIElement::new_application(pid) })
    }

    /// Timeout for messages to this element. Elements read from it start at 500 ms again.
    pub fn with_timeout(self, timeout: Duration) -> Self {
        // SAFETY: We hold the element. A `Duration` is never negative, and 0 means the default.
        unsafe { self.0.set_messaging_timeout(timeout.as_secs_f32()) };
        self
    }

    pub fn pid(&self) -> Result<i32> {
        let mut pid = 0;
        // SAFETY: `pid` is a local `pid_t`, which the call fills.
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
            // SAFETY: A function pointer is as large as the address and never null. No header declares
            // this function, so its type is an assumption that only the running app proves.
            Some(unsafe { std::mem::transmute::<NonNull<c_void>, GetWindow>(symbol) })
        });
        let mut id = 0;
        // SAFETY: We hold the element during the call, and `id` is the one `u32` that it fills. The
        // library with the function is never unloaded.
        status(AXError(unsafe { get.ok_or(Error::Unsupported)?(CFRetained::as_ptr(&self.0).as_ptr(), &mut id) }))?;
        Ok(id)
    }

    fn get(&self, name: &str) -> Result<CFRetained<CFType>> {
        let mut value: *const CFType = ptr::null();
        // SAFETY: `value` is a local that can take the one object pointer the call stores.
        status(unsafe { self.0.copy_attribute_value(&CFString::from_str(name), NonNull::from(&mut value)) })?;
        let value = NonNull::new(value.cast_mut()).ok_or(Error::NoValue)?;
        // SAFETY: Not null, and a Copy function that succeeded leaves one reference that is ours.
        Ok(unsafe { CFRetained::from_raw(value) })
    }

    fn set(&self, name: &str, value: &CFType) -> Result<()> {
        // SAFETY: Both are live CF objects for the call, which sends a copy to the other process. That
        // one refuses a value of the wrong type with an error.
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
        // SAFETY: Accessibility values come from another process and can only hold CF objects. The type
        // of each item is checked below.
        let array: CFRetained<CFArray<CFType>> = unsafe { CFRetained::cast_unchecked(array) };
        array.iter().map(|item| item.downcast::<AXUIElement>().map(Self::wrap).map_err(|_| Error::WrongType)).collect()
    }

    pub fn frame(&self) -> Result<Rect> {
        let (x, y) = self.point("AXPosition")?;
        let (width, height) = self.size("AXSize")?;
        Ok(Rect { x, y, width, height })
    }

    pub fn set_flag(&self, name: &str, value: bool) -> Result<()> {
        self.set(name, CFBoolean::new(value))
    }

    fn set_point(&self, name: &str, (x, y): (f64, f64)) -> Result<()> {
        self.pack(name, AXValueType::CGPoint, CGPoint { x, y })
    }

    fn set_size(&self, name: &str, (width, height): (f64, f64)) -> Result<()> {
        self.pack(name, AXValueType::CGSize, CGSize { width, height })
    }

    /// Moves and resizes a window. The size is set twice because an app may clamp it to the
    /// screen the window is leaving.
    pub fn set_frame(&self, frame: Rect) -> Result<()> {
        let size = (frame.width, frame.height);
        self.set_size("AXSize", size)?;
        self.set_point("AXPosition", (frame.x, frame.y))?;
        self.set_size("AXSize", size)
    }

    pub fn actions(&self) -> Result<Vec<String>> {
        let mut names: *const CFArray = ptr::null();
        // SAFETY: `names` is a local that can take the one object pointer the call stores.
        status(unsafe { self.0.copy_action_names(NonNull::from(&mut names)) })?;
        let names = NonNull::new(names.cast_mut()).ok_or(Error::NoValue)?;
        // SAFETY: Not null, and a Copy function that succeeded leaves one reference that is ours.
        // The items are actions, which AXUIElement.h takes as strings everywhere else.
        let names: CFRetained<CFArray<CFString>> = unsafe { CFRetained::from_raw(names.cast()) };
        Ok(names.iter().map(|name| name.to_string()).collect())
    }

    /// For example `AXPress` or `AXRaise`.
    pub fn perform(&self, action: &str) -> Result<()> {
        // SAFETY: We hold the element, and the name lives through the call. An unknown one is an error.
        status(unsafe { self.0.perform_action(&CFString::from_str(action)) })
    }

    /// `T` must be the C type `kind` names.
    fn unpack<T: Copy>(&self, name: &str, kind: AXValueType) -> Result<T> {
        let value = self.get(name)?;
        copy(&value, kind)
    }

    fn pack<T>(&self, name: &str, kind: AXValueType, mut value: T) -> Result<()> {
        // SAFETY: The call copies `value`, whose type `T` is the C type of `kind`: `set_point` and
        // `set_size` are the only ones who choose the pair.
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
        // SAFETY: `observer` can take the one object pointer the call stores. `on_notification` gets the
        // context that `add` passes, always a `Callback`.
        status(unsafe { AXObserver::create(pid, Some(on_notification), NonNull::from(&mut observer)) })?;
        // SAFETY: Not null, and a Create function that succeeded leaves one reference that is ours.
        let observer = unsafe { CFRetained::from_raw(NonNull::new(observer).ok_or(Error::NoValue)?) };
        if let Some(main) = CFRunLoop::main() {
            // SAFETY: We hold the observer. Its source is a Get result, which the binding retains. The
            // mode is a constant that CoreFoundation sets before our code runs and never changes.
            main.add_source(Some(&*unsafe { observer.run_loop_source() }), unsafe { kCFRunLoopCommonModes });
        }
        let callback: Callback = Box::new(callback);
        let watch = Watch { observer, callback: Box::into_raw(Box::new(callback)) };
        // SAFETY: The callback is `Send`, and only the main thread reads and frees it, see `Drop`. Not
        // settled: `add` uses the observer on its owner's thread while the main thread may deliver
        // from it, and Apple documents no thread rule for that.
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
        // SAFETY: The pointer is the `Callback` that `on_notification` expects. `Drop` frees it only
        // after the source is out of the main loop, and it cannot run while we borrow `self`.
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
                // SAFETY: We still hold the observer, and the binding retains its source. The mode is a
                // constant that CoreFoundation sets before our code runs and never changes.
                main.remove_source(Some(&*unsafe { watch.observer.run_loop_source() }), unsafe {
                    kCFRunLoopCommonModes
                });
            }
            drop(watch.observer);
            // SAFETY: From `Box::into_raw` in `new`, and freed only here. Without the source no callback
            // can start. None is running either: they run on this thread and only hand work on, so they
            // never turn the loop that got us here.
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
    // SAFETY: `add` passed this `Callback`. It is freed on this same main thread, never while a
    // callback runs, and only shared references to it are made.
    let callback = unsafe { &*callback.cast::<Callback>() };
    // SAFETY: The system owns the element during this call. The callback may keep it, so retain it.
    let element = Element::wrap(unsafe { CFRetained::retain(element) });
    // SAFETY: The system owns the name during this call, and it is only read here.
    callback(element, &unsafe { notification.as_ref() }.to_string());
}
