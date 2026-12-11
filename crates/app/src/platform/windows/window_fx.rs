//! Win32 window tweaks the cross-platform UI can't express through winit, and keeping our
//! windows out of the capture.

use std::sync::Mutex;
use std::sync::atomic::{AtomicIsize, Ordering};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWM_WINDOW_CORNER_PREFERENCE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DwmSetWindowAttribute,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_OBJECT_SHOW, EVENT_SYSTEM_FOREGROUND, GA_ROOT, GWL_EXSTYLE, GetAncestor, GetClassNameW,
    GetWindowLongPtrW, HWND_TOPMOST, LWA_ALPHA, OBJID_WINDOW, STYLESTRUCT, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SetLayeredWindowAttributes, SetWindowDisplayAffinity,
    SetWindowLongPtrW, SetWindowPos, WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WINEVENT_OUTOFCONTEXT,
    WM_NCDESTROY, WM_STYLECHANGING, WS_EX_LAYERED,
};

/// Window class of every window that must stay out of the capture (all of ours except the
/// shared window, which the call app captures).
pub const HIDDEN_CLASS: &str = "Mirilla.Hidden";

/// Hidden windows that the capture must include anyway (the drawing layer).
static KEPT: Mutex<Vec<isize>> = Mutex::new(Vec::new());

/// The floating menu, kept above our other "always on top" windows.
static FLOATING: AtomicIsize = AtomicIsize::new(0);

fn is_marked(hwnd: HWND) -> bool {
    let mut name = [0u16; 64];
    // SAFETY: the buffer outlives the call; an invalid window just returns 0.
    let len = unsafe { GetClassNameW(hwnd, &mut name) };
    len > 0 && String::from_utf16_lossy(&name[..len as usize]) == HIDDEN_CLASS
}

/// Leave the window out of every screen capture, ours included, if it is a hidden one.
pub fn hide_if_marked(hwnd: HWND) {
    let kept = KEPT.lock().map(|k| k.contains(&(hwnd.0 as isize)));
    if is_marked(hwnd) && !kept.unwrap_or(false) {
        // SAFETY: plain call on a window of this process; failure leaves it visible.
        let _ = unsafe { SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) };
    }
}

/// Make exactly the windows `ids` visible to the capture among the hidden ones.
/// Main thread only.
pub fn keep_in_capture(ids: &[u64]) -> Result<(), String> {
    let mut kept = KEPT.lock().map_err(|e| e.to_string())?;
    for &old in kept.iter().filter(|old| !ids.contains(&(**old as u64))) {
        let hwnd = HWND(old as *mut _);
        if is_marked(hwnd) {
            // SAFETY: plain call; a window that no longer exists just fails.
            let _ = unsafe { SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) };
        }
    }
    kept.clear();
    for &id in ids {
        // SAFETY: plain call on a window id handed out by `window_id`.
        unsafe { SetWindowDisplayAffinity(HWND(id as *mut _), WDA_NONE) }
            .map_err(|e| e.to_string())?;
        kept.push(id as isize);
    }
    Ok(())
}

/// Whole-window opacity (translucent region editor).
pub fn set_alpha(hwnd: HWND, alpha: f64) {
    make_layered(hwnd);
    let alpha = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    // SAFETY: plain call on a live layered window.
    let _ = unsafe { SetLayeredWindowAttributes(hwnd, Default::default(), alpha, LWA_ALPHA) };
}

pub fn round_corners(hwnd: HWND) {
    let preference: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND;
    // SAFETY: the value outlives the call and its size matches. Fails before Windows 11.
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const preference).cast(),
            size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        )
    };
}

/// Turn on `WS_EX_LAYERED` and keep it on: winit rewrites the extended style whenever a
/// window flag changes (e.g. `set_cursor_hittest`), which would drop it and blank the window.
pub fn make_layered(hwnd: HWND) {
    // SAFETY: live window of this thread; the subclass procedure is a plain function.
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | WS_EX_LAYERED.0 as isize);
        let _ = SetWindowSubclass(hwnd, Some(keep_layered), 1, 0);
    }
}

unsafe extern "system" fn keep_layered(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _data: usize,
) -> LRESULT {
    if msg == WM_STYLECHANGING && wparam.0 as i32 == GWL_EXSTYLE.0 {
        // SAFETY: for WM_STYLECHANGING, lparam points to a STYLESTRUCT we may change.
        let style = unsafe { &mut *(lparam.0 as *mut STYLESTRUCT) };
        style.styleNew |= WS_EX_LAYERED.0;
    }
    if msg == WM_NCDESTROY {
        // SAFETY: removing our own subclass from the window being destroyed.
        let _ = unsafe { RemoveWindowSubclass(hwnd, Some(keep_layered), id) };
    }
    // SAFETY: forwards the message unchanged to the next procedure.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

/// Keep `hwnd` (the floating menu) above our other always-on-top windows, which Windows
/// raises whenever they are shown or focused.
pub fn keep_on_top(hwnd: HWND) {
    FLOATING.store(hwnd.0 as isize, Ordering::Relaxed);
    raise(hwnd);
}

fn raise(hwnd: HWND) {
    // SAFETY: plain call; a window that no longer exists just fails.
    let _ = unsafe {
        SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        )
    };
}

/// Watch this process's windows being shown or focused: hide new hidden windows from the
/// capture (in case no platform call did it) and keep the floating menu on top.
/// Must run on the UI thread, which delivers the events through its message loop.
pub fn watch_windows() {
    let pid = std::process::id();
    for event in [EVENT_OBJECT_SHOW, EVENT_SYSTEM_FOREGROUND] {
        // SAFETY: out-of-context hook with a plain function; it lives until the app exits.
        unsafe {
            SetWinEventHook(
                event,
                event,
                None,
                Some(on_window_event),
                pid,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
    }
}

unsafe extern "system" fn on_window_event(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    // SAFETY: plain call; returns null for anything that isn't a window.
    if hwnd.is_invalid()
        || object != OBJID_WINDOW.0
        || unsafe { GetAncestor(hwnd, GA_ROOT) } != hwnd
    {
        return;
    }
    hide_if_marked(hwnd);
    let floating = FLOATING.load(Ordering::Relaxed);
    if floating != 0 && floating != hwnd.0 as isize {
        raise(HWND(floating as *mut _));
    }
}
