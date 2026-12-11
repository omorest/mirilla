//! Native message boxes, so errors are visible when Mirilla has no console.

use windows::Win32::UI::WindowsAndMessaging::{
    MB_ICONERROR, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MESSAGEBOX_STYLE,
    MessageBoxW,
};
use windows::core::HSTRING;

fn message_box(title: &str, message: &str, style: MESSAGEBOX_STYLE) {
    let (title, message) = (HSTRING::from(title), HSTRING::from(message));
    // SAFETY: both strings are NUL-terminated and outlive the call.
    unsafe {
        MessageBoxW(
            None,
            &message,
            &title,
            style | MB_OK | MB_TOPMOST | MB_SETFOREGROUND,
        );
    }
}

/// Blocks until the user closes it.
pub fn error(title: &str, message: &str) {
    message_box(title, message, MB_ICONERROR);
}

/// Returns at once; the box stays until the user closes it.
pub fn warning(title: &str, message: &str) {
    let (title, message) = (title.to_owned(), message.to_owned());
    std::thread::spawn(move || message_box(&title, &message, MB_ICONWARNING));
}
