//! What Mirilla remembers between runs, in the standard macOS preferences.

use mirilla_core::Rect;
use objc2::rc::autoreleasepool;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};

/// Position and size of the last shared region, in display-local points.
const REGION_KEYS: [&std::ffi::CStr; 4] = [
    c"LastRegionX",
    c"LastRegionY",
    c"LastRegionWidth",
    c"LastRegionHeight",
];

fn defaults() -> *mut AnyObject {
    // SAFETY: plain Foundation getter.
    unsafe { msg_send![class!(NSUserDefaults), standardUserDefaults] }
}

fn key(name: &std::ffi::CStr) -> *mut AnyObject {
    // SAFETY: `name` is a valid C string.
    unsafe { msg_send![class!(NSString), stringWithUTF8String: name.as_ptr()] }
}

pub fn last_region() -> Option<Rect> {
    autoreleasepool(|_| {
        let defaults = defaults();
        if defaults.is_null() {
            return None;
        }
        let mut values = [0.0_f64; 4];
        for (value, name) in values.iter_mut().zip(REGION_KEYS) {
            // SAFETY: plain Foundation calls with a live NSString key.
            unsafe {
                let stored: *mut AnyObject = msg_send![defaults, objectForKey: key(name)];
                if stored.is_null() {
                    return None;
                }
                *value = msg_send![defaults, doubleForKey: key(name)];
            }
        }
        let [x, y, width, height] = values;
        // The file can be edited by hand: don't trust it.
        let sane = values.iter().all(|v| v.is_finite()) && width > 0.0 && height > 0.0;
        sane.then(|| Rect::new(x, y, width, height))
    })
}

pub fn set_last_region(region: Rect) {
    autoreleasepool(|_| {
        let defaults = defaults();
        if defaults.is_null() {
            return;
        }
        let values = [region.x, region.y, region.width, region.height];
        for (value, name) in values.into_iter().zip(REGION_KEYS) {
            // SAFETY: plain Foundation call with a live NSString key.
            unsafe {
                let _: () = msg_send![defaults, setDouble: value, forKey: key(name)];
            }
        }
        // The app may exit right after: make sure the values reach disk.
        // SAFETY: plain Foundation call.
        let _: bool = unsafe { msg_send![defaults, synchronize] };
    });
}
