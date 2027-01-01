//! The banners in which Windows itself shows notifications.
//!
//! All of them come in one window, which is there before the first one and only comes out for them. While
//! ours take their place it is made transparent, for the eye and for the pointer. Nothing in the settings
//! of Windows changes, and the notifications arrive as ever.
use crate::util::{hwnd, id, process_path};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst};
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: &str = "Windows.UI.Core.CoreWindow";
/// The one it was the last time.
static KNOWN: AtomicIsize = AtomicIsize::new(0);
static WANTED: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);

/// Other flyouts have the same class and the same program. This one has no height while it waits, in
/// any language, and a name in English.
fn looks_like(h: HWND) -> bool {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if !process_path(pid).is_some_and(|p| p.to_lowercase().ends_with("\\shellexperiencehost.exe")) {
            return false;
        }
        let mut t = [0u16; 32];
        let n = GetWindowTextW(h, &mut t).max(0) as usize;
        let mut r = RECT::default();
        String::from_utf16_lossy(&t[..n]) == "New notification" || GetWindowRect(h, &mut r).is_ok() && r.bottom == r.top && r.right - r.left > 1
    }
}
/// Whether that is the window of the banners. `class` is its class, which the caller knows already.
pub fn is(h: HWND, class: &str) -> bool {
    let yes = class == CLASS && (KNOWN.load(SeqCst) == id(h) || looks_like(h));
    if yes {
        KNOWN.store(id(h), SeqCst);
    }
    yes
}
fn find() -> Option<HWND> {
    let known = hwnd(KNOWN.load(SeqCst));
    if !known.is_invalid() && unsafe { IsWindow(Some(known)) }.as_bool() && looks_like(known) {
        return Some(known);
    }
    let mut after = None;
    while let Ok(h) = unsafe { FindWindowExW(None, after, w!("Windows.UI.Core.CoreWindow"), None) } {
        if is(h, CLASS) {
            return Some(h);
        }
        after = Some(h);
    }
    None
}
fn set(on: bool) {
    let Some(h) = find() else { return };
    let bits = (WS_EX_LAYERED | WS_EX_TRANSPARENT).0 as isize;
    unsafe {
        let now = GetWindowLongPtrW(h, GWL_EXSTYLE);
        if (now & bits == bits) == on {
            return;
        }
        if on {
            SetWindowLongPtrW(h, GWL_EXSTYLE, now | bits);
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 0, LWA_ALPHA);
        } else {
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA);
            SetWindowLongPtrW(h, GWL_EXSTYLE, now & !bits);
        }
    }
}

/// Keep them out of sight, or let them be seen. Windows puts their program to sleep while it has nothing
/// to do, and whoever asks something of it then waits: so a thread does.
pub fn veil(on: bool) {
    WANTED.store(on, SeqCst);
    if BUSY.swap(true, SeqCst) {
        return;
    }
    crate::util::thread("banners", || loop {
        let on = WANTED.load(SeqCst);
        set(on);
        BUSY.store(false, SeqCst);
        if WANTED.load(SeqCst) == on || BUSY.swap(true, SeqCst) {
            break;
        }
    });
}
/// Give them back, from any process.
pub fn lift() {
    set(false);
}
