//! The frame of File Explorer in our colours. Windows lets any program choose those of a window; what is inside belongs to Explorer.
use crate::util::hwnd;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Edge, title bar and the words on it, as `0xrrggbb`.
pub type Colours = (u32, u32, u32);

pub fn is_explorer(h: isize) -> bool {
    let mut b = [0u16; 32];
    let n = unsafe { GetClassNameW(hwnd(h), &mut b) }.max(0) as usize;
    String::from_utf16_lossy(&b[..n]) == "CabinetWClass"
}

/// `None` gives the window back to Windows.
pub fn frame(h: isize, c: Option<Colours>) {
    /// What Windows understands as "as you like".
    const DEFAULT: u32 = 0xffff_ffff;
    let bgr = |c: u32| (c & 0xff) << 16 | c & 0xff00 | c >> 16 & 0xff;
    let (edge, bar, words) = c.map_or((DEFAULT, DEFAULT, DEFAULT), |c| (bgr(c.0), bgr(c.1), bgr(c.2)));
    let back = if c.is_some() { DWMSBT_NONE.0 as u32 } else { DWMSBT_AUTO.0 as u32 };
    for (what, v) in [(DWMWA_SYSTEMBACKDROP_TYPE, back), (DWMWA_BORDER_COLOR, edge), (DWMWA_CAPTION_COLOR, bar), (DWMWA_TEXT_COLOR, words)] {
        // Windows 10 knows none of these, and then the frame stays as it is.
        let _ = unsafe { DwmSetWindowAttribute(hwnd(h), what, &v as *const u32 as _, 4) };
    }
}
