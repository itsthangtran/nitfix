//! Receives the Services menu. Every `NSServices` entry in Info.plist uses the message
//! `runNitfixService` and carries the feature slug as `NSUserData`.

use crate::{log, main_thread, pasteboard};
use anyhow::Result;
use objc2::{AllocAnyThread, DefinedClass, MainThreadMarker, define_class, msg_send, rc::Retained, runtime::NSObject};
use objc2_app_kit::{NSApplication, NSPasteboard};
use objc2_foundation::NSString;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub slug: String,
    pub paths: Vec<PathBuf>,
    pub text: Option<String>,
}

/// Text to put in place of the selection, for services that return some.
type Reply = Result<Option<String>>;

struct Ivars {
    handler: Box<dyn Fn(Request) -> Reply>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "NitfixServiceProvider"]
    #[ivars = Ivars]
    struct Provider;

    impl Provider {
        #[unsafe(method(runNitfixService:userData:error:))]
        fn run(&self, board: &NSPasteboard, slug: Option<&NSString>, error: *mut *mut NSString) {
            let request = Request {
                slug: slug.map(ToString::to_string).unwrap_or_default(),
                paths: pasteboard::read_paths(board),
                text: pasteboard::read_text(board),
            };
            let result = (self.ivars().handler)(request)
                .and_then(|text| text.map_or(Ok(()), |text| pasteboard::write_text(board, &text)));
            if let Err(problem) = result {
                log::error(format_args!("service failed: {problem}"));
                if !error.is_null() {
                    unsafe { *error = Retained::autorelease_ptr(NSString::from_str(&problem.to_string())) };
                }
            }
        }
    }
);

/// Installs the provider for the life of the app. `handler` runs on the main thread and the
/// calling app waits for it.
pub fn register(handler: impl Fn(Request) -> Reply + Send + 'static) {
    main_thread::run(move || {
        let Some(main) = MainThreadMarker::new() else { return };
        let provider = Provider::alloc().set_ivars(Ivars { handler: Box::new(handler) });
        let provider: Retained<Provider> = unsafe { msg_send![super(provider), init] };
        unsafe { NSApplication::sharedApplication(main).setServicesProvider(Some(&provider)) };
        // The application does not keep its provider alive.
        std::mem::forget(provider);
    });
}
