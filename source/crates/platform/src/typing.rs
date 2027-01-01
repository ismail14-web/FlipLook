//! The languages of the keyboard. Every program has one of its own, so the one that counts is that of the program in front.
use crate::util::hwnd;
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub id: isize,
    /// `FR`; with a number if there are several for the same language.
    pub code: String,
    /// `français (France)`, in its own words.
    pub name: String,
}

fn told(lang: u32, what: u32) -> String {
    let (mut locale, mut b) = ([0u16; 86], [0u16; 86]);
    unsafe {
        LCIDToLocaleName(lang, Some(&mut locale), 0);
        GetLocaleInfoEx(windows::core::PCWSTR(locale.as_ptr()), what, Some(&mut b));
    }
    crate::util::text(&b)
}

/// All that are set up, in the order of Windows.
pub fn all() -> Vec<Layout> {
    let mut ids = [HKL::default(); 32];
    let n = unsafe { GetKeyboardLayoutList(Some(&mut ids)) }.max(0) as usize;
    let mut out: Vec<Layout> = vec![];
    for id in &ids[..n.min(ids.len())] {
        let lang = id.0 as u32 & 0xffff;
        let code = told(lang, LOCALE_SISO639LANGNAME).to_uppercase();
        let same = out.iter().filter(|l| l.code.split(' ').next() == Some(code.as_str())).count();
        out.push(Layout { id: id.0 as isize, code: if same > 0 { format!("{code} {}", same + 1) } else { code }, name: told(lang, LOCALE_SNATIVEDISPLAYNAME) });
    }
    out
}

/// What the program of this window types in.
pub fn current(window: isize) -> isize {
    unsafe { GetKeyboardLayout(GetWindowThreadProcessId(hwnd(window), None)).0 as isize }
}

/// Ask the program of this window to change, which is what Win+Space does too.
pub fn change(window: isize, layout: isize) {
    unsafe {
        let _ = PostMessageW(Some(hwnd(window)), WM_INPUTLANGCHANGEREQUEST, WPARAM(0), LPARAM(layout));
        // What is typed into our own fields follows.
        let _ = ActivateKeyboardLayout(HKL(layout as _), KLF_SETFORPROCESS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn there_is_always_a_keyboard() {
        let all = all();
        assert!(all.iter().all(|l| l.code.len() >= 2 && !l.name.is_empty()), "{all:?}");
        assert!(!all.is_empty());
        let mut codes: Vec<_> = all.iter().map(|l| &l.code).collect();
        codes.dedup();
        assert_eq!(codes.len(), all.len());
    }
}
