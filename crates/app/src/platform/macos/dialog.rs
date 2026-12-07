//! Native alert, so errors are visible when Mirilla is started from Finder or the Dock
//! (there is no terminal to print to).
//!
//! Uses `CFUserNotification`, which the system draws in another process, instead of
//! `NSAlert`: an `NSAlert` runs a modal loop through winit's `NSApplication`, and that
//! aborts once the event loop is gone, which is exactly when we report a fatal error.

use std::ffi::{CString, c_void};

use objc2::rc::autoreleasepool;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};

/// `kCFUserNotificationCautionAlertLevel`.
const CAUTION_ALERT_LEVEL: usize = 2;
/// The response's low bits say which button was clicked (0 default, 1 alternate, 2 other).
const RESPONSE_BUTTON_MASK: usize = 0x3;
/// `kCFUserNotificationCancelResponse`: dismissed without choosing a button.
const CANCEL_RESPONSE: usize = 3;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFUserNotificationDisplayAlert(
        timeout: f64,
        flags: usize,
        icon_url: *const c_void,
        sound_url: *const c_void,
        localization_url: *const c_void,
        alert_header: *const c_void,
        alert_message: *const c_void,
        default_button_title: *const c_void,
        alternate_button_title: *const c_void,
        other_button_title: *const c_void,
        response_flags: *mut usize,
    ) -> i32;

    fn CFUserNotificationDisplayNotice(
        timeout: f64,
        flags: usize,
        icon_url: *const c_void,
        sound_url: *const c_void,
        localization_url: *const c_void,
        alert_header: *const c_void,
        alert_message: *const c_void,
        default_button_title: *const c_void,
    ) -> i32;
}

/// Autoreleased `NSString` (toll-free bridged to `CFStringRef`), or null on failure.
fn ns_string(s: &str) -> *const c_void {
    let c = CString::new(s.replace('\0', " ")).unwrap_or_default();
    // SAFETY: `c` is a valid NUL-terminated UTF-8 string that outlives the call.
    let string: *mut AnyObject =
        unsafe { msg_send![class!(NSString), stringWithUTF8String: c.as_ptr()] };
    string.cast()
}

/// Show an alert and block until the user picks a button. Takes up to three buttons and
/// returns the index of the clicked one (`buttons[0]` is the default). Dismissing the alert
/// any other way, or failing to show it, returns the last button (the "quit"-like one).
pub fn alert(title: &str, message: &str, buttons: &[&str]) -> usize {
    let last = buttons.len().saturating_sub(1);
    autoreleasepool(|_| {
        let button = |i: usize| buttons.get(i).map_or(std::ptr::null(), |b| ns_string(b));
        let mut response: usize = 0;
        // SAFETY: every string is a live autoreleased NSString or null (meaning "none"),
        // and `response` outlives the call. No timeout: wait for the user.
        let status = unsafe {
            CFUserNotificationDisplayAlert(
                0.0,
                CAUTION_ALERT_LEVEL,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                ns_string(title),
                ns_string(message),
                button(0),
                button(1),
                button(2),
                &mut response,
            )
        };
        let clicked = response & RESPONSE_BUTTON_MASK;
        if status != 0 || clicked == CANCEL_RESPONSE {
            last
        } else {
            clicked.min(last)
        }
    })
}

/// Show an alert and return at once, without waiting for the user to dismiss it.
pub fn notice(title: &str, message: &str) {
    autoreleasepool(|_| {
        // SAFETY: both strings are live autoreleased NSStrings; null means "none".
        unsafe {
            CFUserNotificationDisplayNotice(
                0.0,
                CAUTION_ALERT_LEVEL,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                ns_string(title),
                ns_string(message),
                std::ptr::null(),
            );
        }
    });
}
