//! Screen recording permission: asking macOS for it and remembering that we did.

use objc2::rc::autoreleasepool;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};

/// `NSUserDefaults` key set once Mirilla has asked for the permission.
const REQUESTED_KEY: &std::ffi::CStr = c"ScreenRecordingPermissionRequested";

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}

/// Whether macOS currently lets this app record the screen. Never prompts.
pub fn has_screen_capture_access() -> bool {
    // SAFETY: plain C call without arguments.
    unsafe { CGPreflightScreenCaptureAccess() }
}

/// Ask macOS for the screen recording permission. The first time, macOS shows its own
/// prompt and lists the app under Screen & System Audio Recording; after that it does
/// nothing visible. Returns whether the permission is already granted.
pub fn request_screen_capture_access() -> bool {
    // SAFETY: plain C call without arguments.
    unsafe { CGRequestScreenCaptureAccess() }
}

/// Record that the permission has been asked for. Returns `true` the first time only,
/// which is when macOS shows its own prompt.
pub fn mark_permission_requested() -> bool {
    autoreleasepool(|_| {
        // SAFETY: plain Foundation calls; `REQUESTED_KEY` is a valid C string.
        unsafe {
            let defaults: *mut AnyObject = msg_send![class!(NSUserDefaults), standardUserDefaults];
            let key: *mut AnyObject =
                msg_send![class!(NSString), stringWithUTF8String: REQUESTED_KEY.as_ptr()];
            if defaults.is_null() || key.is_null() {
                return false;
            }
            let already: bool = msg_send![defaults, boolForKey: key];
            if !already {
                let _: () = msg_send![defaults, setBool: true, forKey: key];
                // The app is about to exit: make sure the value reaches disk.
                let _: bool = msg_send![defaults, synchronize];
            }
            !already
        }
    })
}
