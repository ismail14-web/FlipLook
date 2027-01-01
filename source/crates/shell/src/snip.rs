//! Screenshots: the screen stands still and dark, and what is chosen lights up.
use crate::jobs::{Link, Msg};
use crate::win;
use flip_compose::{Align, Gfx, TextStyle};
use flip_core::color::Palette;
use flip_core::i18n::tr;
use flip_core::{date, rect};
use flip_platform::clipboard::{self, Clip};
use flip_platform::image::{save_png, Pixels};
use flip_platform::util::{self, hwnd, Monitor};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::Duration;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{FOLDERID_Screenshots, SHGetKnownFolderPath, KF_FLAG_CREATE};
use windows::Win32::UI::WindowsAndMessaging::*;

static ON: AtomicBool = AtomicBool::new(false);

/// While it is, the bar stays below and no window counts as coming to the front.
pub fn on() -> bool {
    ON.load(SeqCst)
}

/// Left, top, right, bottom.
type Area = (i32, i32, i32, i32);

/// What would be in the picture: what was drawn, else the window under the pointer, else its screen.
fn chosen(from: Option<(i32, i32)>, at: (i32, i32), windows: &[Area], screens: &[Area]) -> Option<Area> {
    /// Nobody draws something this small; it was a click.
    const CLICK: i32 = 5;
    let all = screens.iter().copied().reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))?;
    let cut = |a: Area, b: Area| (a.0.max(b.0), a.1.max(b.1), a.2.min(b.2), a.3.min(b.3));
    if let Some(f) = from.filter(|f| (f.0 - at.0).abs() >= CLICK && (f.1 - at.1).abs() >= CLICK) {
        return Some(cut((f.0.min(at.0), f.1.min(at.1), f.0.max(at.0), f.1.max(at.1)), all));
    }
    let under = |r: &&Area| at.0 >= r.0 && at.0 < r.2 && at.1 >= r.1 && at.1 < r.3;
    windows.iter().find(under).map(|r| cut(*r, all)).or(screens.iter().find(under).copied())
}

/// The windows that can be seen, the front one first.
fn windows() -> Vec<Area> {
    unsafe extern "system" fn add(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            let (mut r, mut hidden, mut class) = (RECT::default(), 0u32, [0u16; 32]);
            let seen = IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool();
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut hidden as *mut _ as _, 4);
            let style = GetWindowLongW(h, GWL_EXSTYLE) as u32;
            // Nothing that clicks go through, like our own glass.
            let solid = style & WS_EX_TRANSPARENT.0 == 0;
            let n = GetClassNameW(h, &mut class).max(0) as usize;
            let desktop = matches!(String::from_utf16_lossy(&class[..n]).as_str(), "Progman" | "WorkerW");
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if seen && hidden == 0 && solid && !desktop && pid != std::process::id() && DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32).is_ok() && r.right - r.left > 20 && r.bottom - r.top > 20 {
                (*(l.0 as *mut Vec<Area>)).push((r.left, r.top, r.right, r.bottom));
            }
            true.into()
        }
    }
    let mut v: Vec<Area> = vec![];
    unsafe {
        let _ = EnumWindows(Some(add), LPARAM(&mut v as *mut _ as isize));
    }
    v
}

/// A picture that GDI can draw with and we can write into.
struct Sheet {
    dc: HDC,
    map: HBITMAP,
    bits: *mut u8,
    w: i32,
    h: i32,
}
impl Sheet {
    fn new(w: i32, h: i32) -> Option<Sheet> {
        unsafe {
            let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            let map = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            let dc = CreateCompatibleDC(None);
            SelectObject(dc, map.into());
            Some(Sheet { dc, map, bits: bits as *mut u8, w, h })
        }
    }
    fn of(p: &Pixels) -> Option<Sheet> {
        let mut s = Sheet::new(p.w as i32, p.h as i32)?;
        s.bytes().copy_from_slice(&p.bgra);
        Some(s)
    }
    fn bytes(&mut self) -> &mut [u8] {
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, (self.w * self.h * 4) as usize)
        }
    }
    fn part(&mut self, r: Area) -> Pixels {
        let (w, h) = (self.w, (r.2 - r.0) as usize * 4);
        let all = self.bytes();
        let bgra = (r.1..r.3).flat_map(|y| &all[((y * w + r.0) * 4) as usize..][..h]).copied().collect();
        Pixels { w: (r.2 - r.0) as u32, h: (r.3 - r.1) as u32, bgra }
    }
}
impl Drop for Sheet {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.map.into());
        }
    }
}

/// A tile with words, parted by points in the second colour.
fn tile(gfx: &Gfx, c: &Palette, words: &[&str], scale: f32) -> Option<Sheet> {
    const SIZE: f32 = 13.5;
    const GAP: f32 = 26.0;
    let widths: Vec<f32> = words.iter().map(|w| gfx.shared.measure(w, SIZE, 600, None).0.ceil() + 2.0).collect();
    let (w, h) = (widths.iter().sum::<f32>() + GAP * (words.len() as f32 - 1.0) + 36.0, 38.0);
    let (pw, ph) = ((w * scale).ceil() as u32, (h * scale).ceil() as u32);
    let bgra = gfx
        .offscreen(pw, ph, scale, |p| {
            let a = rect(0.0, 0.0, w, h);
            p.fill(a, 10.0, c.flap.1);
            p.stroke(a, 10.0, 1.0, c.line);
            for x in [0.0, w - 3.0] {
                p.fill(rect(x, h / 2.0 - 5.0, 3.0, 10.0), 0.0, c.flip);
            }
            let mut x = 18.0;
            for (s, w) in words.iter().zip(&widths) {
                if x > 18.0 {
                    p.circle(x - GAP / 2.0, h / 2.0, 2.0, c.flip);
                }
                p.text(s, rect(x, 0.0, *w, h), TextStyle { size: SIZE, weight: 600, align: Align::Center, color: c.digit(), wrap: false });
                x += w + GAP;
            }
        })
        .ok()?;
    Sheet::of(&Pixels { w: pw, h: ph, bgra })
}

struct Desk {
    bright: Sheet,
    dim: Sheet,
    back: Sheet,
    gfx: Rc<Gfx>,
    pal: Palette,
    hint: Option<Sheet>,
    screens: Vec<Monitor>,
    /// The corner of everything, where the pictures begin.
    zero: (i32, i32),
}
impl Desk {
    fn new(pal: Palette) -> Option<Desk> {
        let screens = util::monitors();
        let zero = (screens.iter().map(|m| m.x).min()?, screens.iter().map(|m| m.y).min()?);
        let (w, h) = (screens.iter().map(|m| m.x + m.w).max()? - zero.0, screens.iter().map(|m| m.y + m.h).max()? - zero.1);
        let (mut bright, mut dim, back) = (Sheet::new(w, h)?, Sheet::new(w, h)?, Sheet::new(w, h)?);
        unsafe {
            let dc = GetDC(None);
            let ok = BitBlt(bright.dc, 0, 0, w, h, Some(dc), zero.0, zero.1, SRCCOPY | CAPTUREBLT);
            ReleaseDC(None, dc);
            ok.ok()?;
        }
        let ink = pal.flap.1;
        let ink = [ink.b, ink.g, ink.r].map(|v| (v * 255.0 * 0.5) as u16);
        for (d, s) in dim.bytes().as_chunks_mut::<4>().0.iter_mut().zip(bright.bytes().as_chunks_mut::<4>().0) {
            s[3] = 255;
            for i in 0..3 {
                d[i] = (s[i] as u16 * 105 / 256 + ink[i]).min(255) as u8;
            }
        }
        let gfx = Gfx::new().ok()?;
        gfx.shared.set_locale(flip_core::i18n::tag());
        let hint = tile(&gfx, &pal, &[tr("Drag: a part"), tr("Click: a window"), tr("Enter: the whole screen"), tr("Esc: cancel")], screens[0].scale);
        Some(Desk { bright, dim, back, gfx, pal, hint, screens, zero })
    }
    fn screen(&self, at: (i32, i32)) -> &Monitor {
        let id = util::monitor_at(at.0, at.1);
        self.screens.iter().find(|m| m.id == id).unwrap_or(&self.screens[0])
    }
    fn paint(&self, r: Option<Area>, at: (i32, i32), drawing: bool) {
        unsafe {
            let _ = BitBlt(self.back.dc, 0, 0, self.back.w, self.back.h, Some(self.dim.dc), 0, 0, SRCCOPY);
            let m = self.screen(at);
            if let Some(r) = r {
                let (x, y, w, h) = (r.0 - self.zero.0, r.1 - self.zero.1, r.2 - r.0, r.3 - r.1);
                let _ = BitBlt(self.back.dc, x, y, w, h, Some(self.bright.dc), x, y, SRCCOPY);
                let t = (2.0 * m.scale).round() as i32;
                let bar = |c: flip_core::color::Color, x: i32, y: i32, w: i32, h: i32| {
                    let v = |v: f32| (v * 255.0).round() as u32;
                    let b = CreateSolidBrush(COLORREF(v(c.r) | v(c.g) << 8 | v(c.b) << 16));
                    FillRect(self.back.dc, &RECT { left: x, top: y, right: x + w, bottom: y + h }, b);
                    let _ = DeleteObject(b.into());
                };
                for (x, y, w, h) in [(x, y, w, t), (x, y + h - t, w, t), (x, y, t, h), (x + w - t, y, t, h)] {
                    bar(self.pal.accent, x, y, w, h);
                }
                // The hinges, as on every card of ours.
                let (pw, ph) = (2 * t, (8 * t).min(h));
                for x in [x, x + w - pw] {
                    bar(self.pal.flip, x, y + (h - ph) / 2, pw, ph);
                }
                if drawing {
                    if let Some(s) = tile(&self.gfx, &self.pal, &[&format!("{w} × {h}")], m.scale) {
                        let gap = (8.0 * m.scale) as i32;
                        let below = y + h + gap;
                        let y = if below + s.h < m.y - self.zero.1 + m.h { below } else { y + h - s.h - gap };
                        self.put(&s, (x + w - s.w).max(0), y);
                    }
                }
            }
            if let Some(s) = self.hint.as_ref().filter(|_| !drawing) {
                self.put(s, m.x - self.zero.0 + (m.w - s.w) / 2, m.y - self.zero.1 + (26.0 * m.scale) as i32);
            }
        }
    }
    fn put(&self, s: &Sheet, x: i32, y: i32) {
        let mix = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        unsafe {
            let _ = AlphaBlend(self.back.dc, x, y, s.w, s.h, s.dc, 0, 0, s.w, s.h, mix);
        }
    }
}

unsafe extern "system" fn class(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if m == WM_ERASEBKGND {
            return LRESULT(1);
        }
        DefWindowProcW(h, m, w, l)
    }
}

/// Let something be chosen. `None` if it was called off.
fn choose(pal: Palette) -> Option<Pixels> {
    let mut desk = Desk::new(pal)?;
    let windows = windows();
    let areas: Vec<Area> = desk.screens.iter().map(|m| (m.x, m.y, m.x + m.w, m.y + m.h)).collect();
    unsafe {
        let hi = GetModuleHandleW(None).ok()?;
        let name = w!("FlipLookSnip");
        // The second time it is there already.
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(class), hInstance: hi.into(), hCursor: LoadCursorW(None, IDC_CROSS).ok()?, lpszClassName: name, ..Default::default() });
        let (x, y, w, h) = (desk.zero.0, desk.zero.1, desk.back.w, desk.back.h);
        let title = HSTRING::from(tr("Screenshot"));
        let me = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, name, PCWSTR(title.as_ptr()), WS_POPUP, x, y, w, h, None, None, Some(hi.into()), None).ok()?;
        let id = util::id(me);
        let mut at = util::cursor();
        let (mut from, mut done, mut had) = (None::<(i32, i32)>, None::<Option<Area>>, false);
        let pick = |from, at| chosen(from, at, &windows, &areas);
        desk.paint(pick(None, at), at, false);
        let _ = ShowWindow(me, SW_SHOWNA);
        win::focus(id);
        SetTimer(Some(me), 1, 100, None);
        let mut m = MSG::default();
        while done.is_none() && GetMessageW(&mut m, None, 0, 0).as_bool() {
            // Where it happened, and not where the pointer has got to by now.
            let here = (m.lParam.0 as i16 as i32 + x, (m.lParam.0 >> 16) as i16 as i32 + y);
            let moved = match m.message {
                WM_PAINT => {
                    let mut p = PAINTSTRUCT::default();
                    let dc = BeginPaint(me, &mut p);
                    let _ = BitBlt(dc, 0, 0, w, h, Some(desk.back.dc), 0, 0, SRCCOPY);
                    let _ = EndPaint(me, &p);
                    continue;
                }
                WM_MOUSEMOVE => true,
                WM_LBUTTONDOWN => {
                    SetCapture(me);
                    from = Some(here);
                    true
                }
                WM_LBUTTONUP => {
                    done = from.map(|f| pick(Some(f), here));
                    false
                }
                WM_RBUTTONUP => {
                    done = Some(None);
                    false
                }
                WM_KEYDOWN | WM_SYSKEYDOWN => {
                    match VIRTUAL_KEY(m.wParam.0 as u16) {
                        VK_ESCAPE => done = Some(None),
                        VK_RETURN => {
                            let s = desk.screen(at);
                            done = Some(Some((s.x, s.y, s.x + s.w, s.y + s.h)));
                        }
                        _ => {}
                    }
                    false
                }
                WM_TIMER => {
                    // Whoever goes on to something else does not want a picture.
                    let front = GetForegroundWindow() == me;
                    if had && !front {
                        done = Some(None);
                    }
                    had |= front;
                    false
                }
                _ => {
                    DispatchMessageW(&m);
                    false
                }
            };
            if moved {
                at = here;
                let drawing = from.is_some_and(|f| (f.0 - at.0).abs().min((f.1 - at.1).abs()) >= 5);
                desk.paint(pick(from, at), at, drawing);
                let _ = InvalidateRect(Some(me), None, false);
            }
        }
        let _ = KillTimer(Some(me), 1);
        let _ = ReleaseCapture();
        let _ = DestroyWindow(hwnd(id));
        let r = done??;
        let z = desk.zero;
        (r.2 > r.0 && r.3 > r.1).then(|| desk.bright.part((r.0 - z.0, r.1 - z.1, r.2 - z.0, r.3 - z.1)))
    }
}

/// Where Windows keeps its own.
fn folder() -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Screenshots, KF_FLAG_CREATE, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s.map(PathBuf::from)
    }
}

/// `wait` is for our own panel, which should not be in the picture. Without a host the clipboard is left alone.
pub fn start(link: &Link, host: Option<isize>, pal: Palette, wait: Duration) {
    if ON.swap(true, SeqCst) {
        return;
    }
    let link = link.clone();
    // Not one of `util::thread`, because it has to be of another kind.
    std::thread::spawn(move || {
        std::thread::sleep(wait);
        // What draws the tiles wants a queue on its thread.
        let queue = DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA };
        let _queue = unsafe { RoInitialize(RO_INIT_SINGLETHREADED).and_then(|_| CreateDispatcherQueueController(queue)) };
        let p = choose(pal);
        ON.store(false, SeqCst);
        let Some(p) = p else { return };
        let path = folder().map(|f| f.join(format!("{} {}.png", tr("Screenshot"), date::stamp(util::local_now()))));
        let saved = path.filter(|path| save_png(path, &p).is_ok());
        let bytes = saved.as_ref().and_then(|p| std::fs::read(p).ok());
        let there = host.is_some_and(|host| clipboard::write(host, &bytes.map_or(Clip::Image(p.clone()), Clip::Png)));
        link.send(Msg::Snipped(crate::jobs::keep_picture(&p, None, true), saved, there));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_part_a_window_or_the_screen() {
        let screens = [(0, 0, 1920, 1080), (1920, 0, 3200, 1024)];
        let windows = [(100, 100, 400, 300), (-8, -8, 1928, 1040)];
        let pick = |from, at| chosen(from, at, &windows, &screens);
        // Drawn from any corner, and never beyond the screens.
        assert_eq!(pick(Some((300, 200)), (250, 90)), Some((250, 90, 300, 200)));
        assert_eq!(pick(Some((3100, 900)), (3300, 1200)), Some((3100, 900, 3200, 1080)));
        // A click with an unsteady hand is still one.
        assert_eq!(pick(Some((150, 150)), (152, 151)), Some((100, 100, 400, 300)));
        // What lies in front counts, and a maximised window sticks out.
        assert_eq!(pick(None, (700, 700)), Some((0, 0, 1928, 1040)));
        assert_eq!(pick(None, (2500, 500)), Some((1920, 0, 3200, 1024)));
    }
    #[test]
    fn a_part_of_a_picture() {
        let p = Pixels { w: 3, h: 2, bgra: (0..24).collect() };
        let part = Sheet::of(&p).unwrap().part((1, 0, 3, 2));
        assert_eq!((part.w, part.h), (2, 2));
        assert_eq!(part.bgra, [4, 5, 6, 7, 8, 9, 10, 11, 16, 17, 18, 19, 20, 21, 22, 23]);
    }
}
