//! A window pours into its icon when it is minimised or closed, and comes out of it again.
//!
//! The window manager keeps the picture of a minimised window. So strips of the window in front are kept at hand, invisible, and
//! when it goes they are bent towards the icon. Of a closed window nothing is left, so its picture is taken when the mouse goes
//! down on the button that closes it; it stays in memory and is gone with the animation. A thread and a window of its own do all
//! this, and nothing runs while nothing moves.
//!
//! A window that comes back is empty until its program has painted it. A picture in front of it hides that.
//!
//! Whatever minimises or closes a window without a word before, like a key, is left to the animation of Windows: two at once look broken.
use crate::thumbs::{shared, Tree};
use flip_shapes::{rect, Rect};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicIsize, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForSystem, GetDpiForWindow, GetSystemMetricsForDpi, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_numerics::Matrix4x4;

/// Enough for the bend to look round.
const STRIPS: i32 = 32;
/// A window that comes back is empty until its program has painted it. For this long its picture stays in front.
const PAINT: Duration = Duration::from_millis(250);
/// Some programs take a while to come back at all.
const PATIENCE: Duration = Duration::from_millis(1500);
/// After a hiccup the movement goes on from where it was, instead of leaping ahead.
const STEP: Duration = Duration::from_millis(34);
const WAKE: u32 = WM_APP + 1;
/// Timers: the size of the window has settled; the mouse button was let go of and nothing came of it.
const RESIZED: usize = 1;
const LET_GO: usize = 2;

/// A window, and where it goes. Everything in pixels of the desktop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Way {
    pub window: isize,
    pub icon: Rect,
    /// The screen this happens on, and the window of the bar there, which stays on top.
    pub screen: Rect,
    pub bar: isize,
}

enum Ask {
    /// This window is in front now: be ready for it to go.
    Hold(Option<Way>),
    /// Bring this one out of its icon, then say so.
    Rise(Way),
    Time(Duration),
}

pub struct Genie {
    tx: Sender<Ask>,
    thread: u32,
}

impl Genie {
    /// `risen` hears when a window may be brought back.
    pub fn new(risen: impl Fn(isize) + Send + 'static) -> Option<Genie> {
        let (tx, rx) = channel();
        let (id, started) = channel();
        std::thread::Builder::new()
            .name("genie".into())
            .spawn(move || {
                let Ok(win) = canvas() else { return };
                let _ = id.send(unsafe { GetCurrentThreadId() });
                // It does little, but that has to be in time for every picture of the screen.
                let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
                Stage { win, tree: None, held: None, again: None, copy: None, places: HashMap::new(), time: Duration::ZERO, risen: Box::new(risen) }.run(rx);
            })
            .ok()?;
        Some(Genie { tx, thread: started.recv().ok()? })
    }
    fn ask(&self, a: Ask) {
        if self.tx.send(a).is_ok() {
            let _ = unsafe { PostThreadMessageW(self.thread, WAKE, WPARAM(0), LPARAM(0)) };
        }
    }
    pub fn hold(&self, way: Option<Way>) {
        self.ask(Ask::Hold(way));
    }
    /// This window is about to be minimised.
    pub fn ready(&self, window: isize) {
        plain(window);
    }
    pub fn rise(&self, way: Way) {
        self.ask(Ask::Rise(way));
    }
    /// How long a window takes.
    pub fn time(&self, t: Duration) {
        self.ask(Ask::Time(t));
    }
}
impl Drop for Genie {
    fn drop(&mut self) {
        let _ = unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

/// A window that covers a screen while something moves. It lets every click through.
fn canvas() -> Result<HWND> {
    unsafe {
        let ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_LAYERED;
        let h = CreateWindowExW(ex, w!("Static"), w!(""), WS_POPUP, 0, 0, 1, 1, None, None, None, None)?;
        SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA)?;
        // Not a program in full screen, whatever its size.
        let _ = SetPropW(h, w!("NonRudeHWND"), Some(HANDLE(1 as _)));
        Ok(h)
    }
}

/// One strip: its picture, how high that is, which part of the window it shows, and how to bend it.
struct Strip {
    id: isize,
    h: f32,
    part: (f32, f32),
    look: IDCompositionVisual3,
}

/// A window with its strips.
struct Held {
    way: Way,
    /// Where it was seen last.
    at: Rect,
    /// How big its picture was when it was cut.
    size: SIZE,
    /// Cut for another size than the window has now.
    stale: bool,
    strips: Vec<Strip>,
    hooks: Vec<HWINEVENTHOOK>,
}

impl Held {
    fn vanish(&self) {
        for strip in &self.strips {
            let _ = unsafe { strip.look.SetVisible(false) };
        }
    }
    /// Put the strips where they are at a time from 0 (in place) to 1 (in the icon).
    fn bend(&self, t: f32) {
        let s = self.way.screen;
        let (from, to) = (self.at.offset(-s.x, -s.y), self.way.icon.offset(-s.x, -s.y));
        for strip in &self.strips {
            let (a, b) = strip.part;
            let _ = unsafe {
                match bend(edge(from, to, t, a), edge(from, to, t, b), self.size.cx as f32, strip.h) {
                    Some(m) => strip.look.SetTransform2(&m).and_then(|_| strip.look.SetVisible(true)),
                    None => strip.look.SetVisible(false),
                }
            };
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Went {
    Minimised,
    Closed,
    Moved,
    Released,
    Closing,
}
thread_local! {
    static NEWS: RefCell<Vec<(isize, Went)>> = const { RefCell::new(vec![]) };
}
unsafe extern "system" fn hook(_: HWINEVENTHOOK, ev: u32, h: HWND, obj: i32, child: i32, _: u32, _: u32) {
    if obj != OBJID_WINDOW.0 || child != 0 {
        return;
    }
    let went = match ev {
        EVENT_SYSTEM_MINIMIZESTART => Went::Minimised,
        EVENT_SYSTEM_CAPTURESTART => {
            let top = unsafe { GetAncestor(h, GA_ROOT) };
            match button(top) {
                Some(Button::Minimise) => return plain(top.0 as isize),
                Some(Button::Close) => Went::Closing,
                None => return,
            }
        }
        // The button was let go of. If that minimises the window, it happens now.
        EVENT_SYSTEM_CAPTUREEND => Went::Released,
        EVENT_OBJECT_HIDE | EVENT_OBJECT_DESTROY => Went::Closed,
        _ => Went::Moved,
    };
    let h = if matches!(went, Went::Released | Went::Closing) { unsafe { GetAncestor(h, GA_ROOT) } } else { h };
    NEWS.with_borrow_mut(|n| n.push((h.0 as isize, went)));
    // Waiting for messages goes on after this returns.
    let _ = unsafe { PostThreadMessageW(GetCurrentThreadId(), WAKE, WPARAM(0), LPARAM(0)) };
}

/// The window that comes and goes without what Windows does by itself, or 0. That has to be settled before it goes, or both
/// are seen at once. And it cannot stay that way: a closing window is only kept for as long as Windows fades it.
static PLAIN: AtomicIsize = AtomicIsize::new(0);

fn plain(h: isize) {
    let set = |h: isize, on: bool| unsafe {
        let on = BOOL::from(on);
        let _ = DwmSetWindowAttribute(HWND(h as _), DWMWA_TRANSITIONS_FORCEDISABLED, &on as *const _ as _, 4);
    };
    let was = PLAIN.swap(h, SeqCst);
    if was != h {
        if was != 0 {
            set(was, false);
        }
        if h != 0 {
            set(h, true);
        }
    }
}

enum Button {
    Minimise,
    Close,
}
/// The button in the corner of this window the pointer is on. Programs that draw their own put them in the same place.
fn button(h: HWND) -> Option<Button> {
    let (r, mut p) = (bounds(h.0 as isize)?, POINT::default());
    // The scale of the screen: old programs believe it is always 1.
    let (mut dpi, mut same) = (96, 96);
    unsafe {
        let _ = GetCursorPos(&mut p);
        let _ = GetDpiForMonitor(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
    }
    let k = dpi as f32 / 96.0;
    let (x, y) = ((r.right() - p.x as f32) / k, (p.y as f32 - r.y) / k);
    match x {
        _ if !(0.0..48.0).contains(&y) => None,
        0.0..46.0 => Some(Button::Close),
        86.0..150.0 => Some(Button::Minimise),
        _ => None,
    }
}

struct Stage {
    win: HWND,
    tree: Option<Tree>,
    held: Option<Held>,
    /// A window that had no picture of its size yet, to be tried once more.
    again: Option<Way>,
    /// What the window looked like that is about to close, and the window that shows it, out of sight.
    copy: Option<(Held, HWND)>,
    /// Where minimised windows were.
    places: HashMap<isize, Rect>,
    time: Duration,
    risen: Box<dyn Fn(isize)>,
}

impl Stage {
    fn run(mut self, rx: Receiver<Ask>) {
        let mut m = MSG::default();
        while unsafe { GetMessageW(&mut m, None, 0, 0) }.as_bool() {
            match m.message {
                WAKE => {}
                WM_TIMER => {
                    let _ = unsafe { KillTimer(Some(self.win), m.wParam.0) };
                    if m.wParam.0 == LET_GO {
                        plain(0);
                        self.forget();
                    }
                    if let Some(w) = self.again.take().or(self.held.as_ref().filter(|h| h.stale).map(|h| h.way)) {
                        self.hold(Some(w));
                    }
                }
                _ => _ = unsafe { DispatchMessageW(&m) },
            }
            for (h, went) in NEWS.take() {
                self.went(h, went);
            }
            while let Ok(a) = rx.try_recv() {
                match a {
                    Ask::Time(t) => self.time = t,
                    Ask::Hold(way) => {
                        self.hold(way);
                        self.again = way.filter(|_| self.held.is_none());
                        if self.again.is_some() {
                            unsafe { SetTimer(Some(self.win), RESIZED, 300, None) };
                        }
                    }
                    Ask::Rise(way) => self.rise(way),
                }
            }
        }
        self.hold(None);
    }
    fn went(&mut self, h: isize, went: Went) {
        // The hooks also hear of menus and tips of the same program.
        let Some(held) = self.held.as_mut().filter(|x| x.way.window == h) else { return };
        match went {
            Went::Moved => {
                if let Some(r) = bounds(h) {
                    if (r.w, r.h) != (held.at.w, held.at.h) {
                        // This comes with every step of the mouse; they are cut again when it rests.
                        held.stale = true;
                        unsafe { SetTimer(Some(self.win), RESIZED, 200, None) };
                    }
                    held.at = r;
                }
            }
            Went::Minimised => {
                self.places.insert(h, held.at);
                // Otherwise Windows is moving it already.
                if PLAIN.load(SeqCst) == h {
                    // It may have changed a moment ago. Strips of another size would show it blown up.
                    let (way, cut) = (held.way, held.size);
                    if self.size(HWND(h as _)).is_some_and(|s| s != cut) {
                        self.hold(Some(way));
                    }
                    self.play(self.held.as_ref(), |t| t, self.time);
                    plain(0);
                }
            }
            Went::Closing => {
                let way = held.way;
                self.forget();
                let _ = unsafe { KillTimer(Some(self.win), LET_GO) };
                // Gone in the meantime? Then this is a picture of what was behind it.
                let Some((at, w)) = bounds(h).filter(|_| !secret(h)).and_then(|at| Some((at, photo(at)?))) else { return };
                if bounds(h) != Some(at) {
                    let _ = unsafe { DestroyWindow(w) };
                    return;
                }
                match self.cut(way, w, at, (0, 0)) {
                    Some(c) => {
                        // Already in place underneath, or there is nothing to see for a moment when it goes.
                        c.bend(0.0);
                        self.copy = Some((c, w));
                        self.commit();
                        self.show(&way, h);
                        plain(h);
                    }
                    None => _ = unsafe { DestroyWindow(w) },
                }
            }
            // It may take a moment to close.
            Went::Released => {
                let wait = if self.copy.is_some() { 1500 } else { 300 };
                unsafe { SetTimer(Some(self.win), LET_GO, wait, None) };
            }
            Went::Closed => {
                self.places.remove(&h);
                self.play(self.copy.as_ref().map(|c| &c.0), |t| t, self.time);
                self.hold(None);
            }
        }
    }
    fn hold(&mut self, way: Option<Way>) {
        if let (Some(h), Some(w)) = (&mut self.held, way) {
            if h.way.window == w.window && !h.stale && picture(self.win, HWND(w.window as _)) == Some(h.size) {
                h.way = w;
                return;
            }
        }
        plain(0);
        self.forget();
        if let Some(old) = self.held.take() {
            self.release(old);
        }
        self.held = way.filter(|_| !self.time.is_zero()).and_then(|w| {
            let at = bounds(w.window).or_else(|| self.places.get(&w.window).copied())?;
            // Right after a change of size there is still the old picture.
            let at = fit(at, self.size(HWND(w.window as _))?)?;
            let mut held = self.cut(w, HWND(w.window as _), at, border(w.window))?;
            held.hooks = listen(HWND(w.window as _));
            Some(held)
        });
        self.commit();
    }
    fn commit(&mut self) {
        if self.tree.as_ref().is_some_and(|t| !t.valid() || unsafe { t.dev.Commit() }.is_err()) {
            self.tree = None;
        }
    }
    /// The picture of a window that did not close after all, or has done so.
    fn forget(&mut self) {
        if let Some((c, w)) = self.copy.take() {
            let _ = unsafe { ShowWindow(self.win, SW_HIDE) };
            self.release(c);
            self.commit();
            let _ = unsafe { DestroyWindow(w) };
        }
    }
    fn release(&self, old: Held) {
        for k in old.hooks {
            let _ = unsafe { UnhookWinEvent(k) };
        }
        for s in old.strips {
            let _ = unsafe { DwmUnregisterThumbnail(s.id) };
            if let Some(t) = &self.tree {
                let _ = unsafe { t.host.RemoveVisual(&s.look) };
            }
        }
    }
    fn size(&self, source: HWND) -> Option<SIZE> {
        picture(self.win, source)
    }
    /// Cut what `source` shows into strips, without what is to the left of and above `skip`.
    fn cut(&mut self, way: Way, source: HWND, at: Rect, (left, above): (i32, i32)) -> Option<Held> {
        if self.tree.as_ref().is_none_or(|t| !t.valid()) {
            self.tree = Tree::new(self.win);
        }
        let (t, make) = (self.tree.as_ref()?, shared()?);
        let size = self.size(source)?;
        if size.cx < 8 || size.cy < STRIPS {
            return None;
        }
        let mut held = Held { way, at, size, stale: false, strips: vec![], hooks: vec![] };
        for i in 0..STRIPS {
            // Each reaches a little under the next, or the background shines through between them.
            let (top, bottom) = (i * size.cy / STRIPS, ((i + 1) * size.cy / STRIPS + 2).min(size.cy));
            const ENABLE_3D: u32 = 0x400_0000;
            let p = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_OPACITY | ENABLE_3D,
                rcDestination: RECT { left: 0, top: 0, right: size.cx, bottom: bottom - top },
                rcSource: RECT { left, top: above + top, right: left + size.cx, bottom: above + bottom },
                opacity: 255,
                fVisible: true.into(),
                ..Default::default()
            };
            let (mut v, mut id) = (std::ptr::null_mut(), 0isize);
            let look = unsafe {
                make(self.win, source, 2, &p, t.dev.as_raw(), &mut v, &mut id).ok().and_then(|_| {
                    let v: IDCompositionVisual2 = IUnknown::from_raw(v).cast()?;
                    let look: IDCompositionVisual3 = t.dev.CreateVisual()?.cast()?;
                    look.AddVisual(&v, false, None)?;
                    look.SetVisible(false)?;
                    t.host.AddVisual(&look, false, None)?;
                    Ok(look)
                })
            };
            let Ok(look) = look else {
                let _ = unsafe { DwmUnregisterThumbnail(id) };
                self.release(held);
                return None;
            };
            held.strips.push(Strip { id, h: (bottom - top) as f32, part: (top as f32 / size.cy as f32, bottom as f32 / size.cy as f32), look });
        }
        Some(held)
    }
    fn rise(&mut self, way: Way) {
        let h = way.window;
        // Clicked again while it was on its way, it is there already. And without a picture of it Windows brings it back.
        let at = Some(h).filter(|h| iconic(*h)).and_then(|_| place(h, self.places.get(&h).copied(), self.size(HWND(h as _))?));
        if let Some(at) = at {
            self.places.insert(h, at);
            self.hold(Some(way));
        }
        if at.is_none() || !iconic(h) || self.held.as_ref().is_none_or(|x| x.way != way) {
            plain(0);
            return (self.risen)(h);
        }
        plain(h);
        self.play(self.held.as_ref(), |t| 1.0 - t, self.time.mul_f32(0.85));
        self.arrive(way);
    }
    /// The picture is in place. Bring the window back behind it, and take it away when there is something to see.
    fn arrive(&mut self, way: Way) {
        let h = way.window;
        let at = self.held.as_ref().map(|x| x.at);
        // What moved so far is live, and would show the empty window.
        if let Some((at, w)) = at.filter(|_| !secret(h)).and_then(|at| Some((at, photo(at)?))) {
            match self.cut(way, w, at, (0, 0)) {
                Some(c) => {
                    c.bend(0.0);
                    self.copy = Some((c, w));
                    self.commit();
                    let _ = unsafe { DwmFlush() };
                    if let Some(x) = &self.held {
                        x.vanish();
                    }
                    self.commit();
                }
                None => _ = unsafe { DestroyWindow(w) },
            }
        }
        (self.risen)(h);
        let (asked, mut back) = (Instant::now(), None::<Instant>);
        loop {
            let here = unsafe { IsWindowVisible(HWND(h as _)) }.as_bool() && !iconic(h);
            match back {
                // Minimised again: that is an animation of its own, which comes next.
                Some(_) if !here => break,
                Some(t) if t.elapsed() > PAINT => {
                    plain(0);
                    break;
                }
                None if here => back = Some(Instant::now()),
                None if asked.elapsed() > PATIENCE => {
                    plain(0);
                    break;
                }
                _ => {}
            }
            let _ = unsafe { DwmFlush() };
        }
        self.clear(self.held.as_ref());
        self.forget();
    }
    /// Move the strips, once for every picture the screen shows. A window that has arrived in its place stays to be seen.
    fn play(&self, held: Option<&Held>, way: impl Fn(f32) -> f32, time: Duration) {
        let (Some(h), Some(t)) = (held, &self.tree) else { return };
        let rising = way(1.0) == 0.0;
        let (mut gone, mut last) = (Duration::ZERO, None::<Instant>);
        loop {
            // Someone changed their mind in the meantime.
            if unsafe { IsWindowVisible(HWND(h.way.window as _)) }.as_bool() && !iconic(h.way.window) {
                break;
            }
            let k = (gone.as_secs_f32() / time.as_secs_f32().max(0.001)).min(1.0);
            h.bend(way(k));
            if unsafe { t.dev.Commit() }.is_err() {
                break;
            }
            if last.is_none() {
                self.show(&h.way, h.way.bar);
            }
            let _ = unsafe { DwmFlush() };
            if k >= 1.0 {
                break;
            }
            // Time starts with the first picture that is seen.
            let now = Instant::now();
            gone += last.map_or(Duration::ZERO, |l| (now - l).min(STEP));
            last = Some(now);
        }
        if !rising {
            self.clear(held);
        }
    }
    fn clear(&self, held: Option<&Held>) {
        if let Some(h) = held {
            h.vanish();
        }
        let _ = unsafe { ShowWindow(self.win, SW_HIDE) };
        if let Some(t) = &self.tree {
            let _ = unsafe { t.dev.Commit() };
        }
    }
    /// Cover the screen, right under this window.
    fn show(&self, way: &Way, under: isize) {
        let (s, flags) = (way.screen, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        let _ = unsafe { SetWindowPos(self.win, Some(HWND(under as _)), s.x as i32, s.y as i32, s.w as i32, s.h as i32, flags) };
    }
}

/// Hear what happens to a window.
fn listen(h: HWND) -> Vec<HWINEVENTHOOK> {
    let mut pid = 0;
    let thread = unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    [
        (EVENT_SYSTEM_CAPTURESTART, EVENT_SYSTEM_CAPTUREEND),
        (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZESTART),
        (EVENT_OBJECT_DESTROY, EVENT_OBJECT_DESTROY),
        (EVENT_OBJECT_HIDE, EVENT_OBJECT_HIDE),
        (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE),
    ]
    .map(|(a, b)| unsafe { SetWinEventHook(a, b, None, Some(hook), pid, thread, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS) })
    .to_vec()
}

/// Does this window forbid pictures of it?
fn secret(h: isize) -> bool {
    let mut how = 0;
    unsafe { GetWindowDisplayAffinity(HWND(h as _), &mut how) }.is_ok() && how != 0
}

/// What this part of the screen looks like now, shown by a window of ours far off the screen.
fn photo(at: Rect) -> Option<HWND> {
    unsafe {
        let size = SIZE { cx: at.w as i32, cy: at.h as i32 };
        let ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT;
        let w = CreateWindowExW(ex, w!("Static"), w!(""), WS_POPUP, -32000, -32000, size.cx, size.cy, None, None, None, None).ok()?;
        let screen = GetDC(None);
        let (dc, bmp) = (CreateCompatibleDC(Some(screen)), CreateCompatibleBitmap(screen, size.cx, size.cy));
        let old = SelectObject(dc, bmp.into());
        let ok = BitBlt(dc, 0, 0, size.cx, size.cy, Some(screen), at.x as i32, at.y as i32, SRCCOPY)
            .and_then(|_| UpdateLayeredWindow(w, None, None, Some(&size), Some(dc), Some(&POINT::default()), COLORREF(0), None, ULW_OPAQUE));
        SelectObject(dc, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        if ok.is_err() {
            let _ = DestroyWindow(w);
            return None;
        }
        let _ = ShowWindow(w, SW_SHOWNOACTIVATE);
        Some(w)
    }
}

/// How big the picture of a window is, if the window manager has one. Of a window it has never seen it shows a white card with an icon.
pub(crate) fn picture(ours: HWND, source: HWND) -> Option<SIZE> {
    unsafe {
        let id = DwmRegisterThumbnail(ours, source).ok()?;
        let size = DwmQueryThumbnailSourceSize(id);
        let _ = DwmUnregisterThumbnail(id);
        size.ok().filter(|s| !iconic(source.0 as isize) || !card(*s, GetDpiForSystem()))
    }
}
fn card(s: SIZE, dpi: u32) -> bool {
    let is = |n: i32, of: f32| (n as f32 - of * dpi as f32 / 96.0).abs() < 2.0;
    is(s.cx, 200.0) && is(s.cy, 113.0)
}

/// Where the picture of a minimised window belongs. `seen` is where the window was, if it was seen leaving.
fn place(h: isize, seen: Option<Rect>, size: SIZE) -> Option<Rect> {
    let w = HWND(h as _);
    let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        GetWindowPlacement(w, &mut p).ok()?;
        GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), &mut m).ok().ok()?;
    }
    let of = |r: RECT| rect(r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32);
    let told = if p.flags.contains(WPF_RESTORETOMAXIMIZED) {
        of(m.rcWork)
    } else {
        of(p.rcNormalPosition).offset((m.rcWork.left - m.rcMonitor.left) as f32, (m.rcWork.top - m.rcMonitor.top) as f32)
    };
    seen.and_then(|r| fit(r, size)).or_else(|| fit(told, size))
}
/// The invisible border a window is grabbed by, on its left and above. Its picture starts with that, though the size of the picture
/// is without. Only a maximised window has it above, where it hangs over the edge of the screen.
fn border(h: isize) -> (i32, i32) {
    let w = HWND(h as _);
    let (mut all, mut seen) = (RECT::default(), RECT::default());
    let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    unsafe {
        if iconic(h) && GetWindowPlacement(w, &mut p).is_ok() && p.flags.contains(WPF_RESTORETOMAXIMIZED) {
            let dpi = GetDpiForWindow(w);
            let b = GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
            return (b, b);
        }
        let ok = GetWindowRect(w, &mut all).and_then(|_| DwmGetWindowAttribute(w, DWMWA_EXTENDED_FRAME_BOUNDS, &mut seen as *mut _ as _, size_of::<RECT>() as u32));
        if ok.is_err() {
            return (0, 0);
        }
    }
    ((seen.left - all.left).clamp(0, 24), (seen.top - all.top).clamp(0, 24))
}
/// Make room for a picture of this size where a window with its border was. A picture of quite another size is not of that window in
/// that place, and would only be seen distorted.
fn fit(r: Rect, s: SIZE) -> Option<Rect> {
    let (w, h) = (s.cx as f32, s.cy as f32);
    if (r.w - w).abs() > 48.0 || (r.h - h).abs() > 48.0 {
        return None;
    }
    // A maximised window hangs over every edge of the screen, any other one not above.
    Some(rect(r.x + (r.w - w) / 2.0, if h > r.h { r.y + (r.h - h) / 2.0 } else { r.y }, w, h))
}

fn iconic(h: isize) -> bool {
    unsafe { IsIconic(HWND(h as _)) }.as_bool()
}
/// What can be seen of a window, without the border it is grabbed by. `None` for one that is not there.
fn bounds(h: isize) -> Option<Rect> {
    unsafe {
        let w = HWND(h as _);
        let mut r = RECT::default();
        if iconic(h) || !IsWindowVisible(w).as_bool() {
            return None;
        }
        DwmGetWindowAttribute(w, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32).ok()?;
        Some(rect(r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32))
    }
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Where a line across the window is at a time `t` from 0 (in place) to 1 (in the icon): left, right and height.
/// `v` is how far down the window the line is. First the sides bend towards the icon, then everything slides along them.
fn edge(from: Rect, to: Rect, t: f32, v: f32) -> (f32, f32, f32) {
    let (bent, slid) = (smooth(t / 0.45), smooth((t - 0.08) / 0.92));
    let down = to.cy() >= from.cy();
    let end = to.cy();
    // The side that is far from the icon, and the way from there.
    let far = if down { from.y } else { from.bottom() };
    let rest = from.y + from.h * v;
    let y = rest + (end - far) * slid;
    // Whatever has got there is in the icon.
    let y = if down { y.min(end.max(rest)) } else { y.max(end.min(rest)) };
    let along = smooth((y - far) / (end - far).abs().max(1.0) * if down { 1.0 } else { -1.0 }) * bent;
    let mix = |a: f32, b: f32| a + (b - a) * along;
    (mix(from.x, to.x), mix(from.right(), to.right()), y)
}

/// Puts a picture of `w`×`h` between two lines of different length. `None` if there is nothing between them.
fn bend(a: (f32, f32, f32), b: (f32, f32, f32), w: f32, h: f32) -> Option<Matrix4x4> {
    let (wide, next) = (a.1 - a.0, b.1 - b.0);
    if b.2 - a.2 < 0.05 || wide < 0.5 || next < 0.5 {
        return None;
    }
    // Perspective: the picture leans away from the eye where it is narrow.
    let q = wide / next;
    let mut m = Matrix4x4 { M11: wide / w, M33: 1.0, M41: a.0, M42: a.2, M44: 1.0, ..Default::default() };
    (m.M21, m.M22, m.M24) = ((b.0 * q - a.0) / h, (b.2 * q - a.2) / h, (q - 1.0) / h);
    Some(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FROM: Rect = Rect { x: 200.0, y: 100.0, w: 800.0, h: 600.0 };
    const ICON: Rect = Rect { x: 900.0, y: 1000.0, w: 40.0, h: 40.0 };

    #[test]
    fn starts_in_place_and_ends_in_the_icon() {
        for (icon, v) in [(ICON, 0.0), (ICON, 1.0), (rect(900.0, 10.0, 40.0, 40.0), 0.3)] {
            assert_eq!(edge(FROM, icon, 0.0, v), (200.0, 1000.0, 100.0 + 600.0 * v));
            let (l, r, y) = edge(FROM, icon, 1.0, v);
            assert!((l - icon.x).abs() < 0.01 && (r - icon.right()).abs() < 0.01 && (y - icon.cy()).abs() < 0.01);
        }
    }
    #[test]
    fn pictures_go_where_the_window_was() {
        let screen = rect(0.0, 0.0, 1920.0, 1080.0);
        let s = |cx, cy| SIZE { cx, cy };
        assert_eq!(fit(screen, s(1938, 1098)), Some(rect(-9.0, -9.0, 1938.0, 1098.0)));
        assert_eq!(fit(screen, s(1920, 1080)), Some(screen));
        assert_eq!(fit(rect(100.0, 50.0, 900.0, 600.0), s(882, 591)), Some(rect(109.0, 50.0, 882.0, 591.0)));
        // A picture of something else is not stretched.
        assert_eq!(fit(FROM, s(640, 480)), None);
    }
    #[test]
    fn knows_the_card_that_is_no_picture() {
        assert!(card(SIZE { cx: 250, cy: 141 }, 120) && card(SIZE { cx: 200, cy: 113 }, 96));
        assert!(!card(SIZE { cx: 486, cy: 802 }, 120));
    }
    #[test]
    fn never_folds_over() {
        for icon in [ICON, rect(100.0, 10.0, 40.0, 40.0), rect(500.0, 600.0, 40.0, 40.0)] {
            for t in 0..=50 {
                let lines: Vec<_> = (0..=STRIPS).map(|i| edge(FROM, icon, t as f32 / 50.0, i as f32 / STRIPS as f32)).collect();
                assert!(lines.windows(2).all(|l| l[1].2 >= l[0].2 - 0.01) && lines.iter().all(|l| l.1 > l.0), "at {t}");
            }
        }
    }
    #[test]
    fn corners_of_a_strip_go_where_they_should() {
        let (a, b) = ((10.0, 110.0, 5.0), (30.0, 70.0, 25.0));
        let m = bend(a, b, 200.0, 10.0).unwrap();
        let put = |x: f32, y: f32| {
            let q = y * m.M24 + m.M44;
            ((x * m.M11 + y * m.M21 + m.M41) / q, (x * m.M12 + y * m.M22 + m.M42) / q)
        };
        for (p, x, y) in [(put(0.0, 0.0), 10.0, 5.0), (put(200.0, 0.0), 110.0, 5.0), (put(0.0, 10.0), 30.0, 25.0), (put(200.0, 10.0), 70.0, 25.0)] {
            assert!((p.0 - x).abs() < 0.01 && (p.1 - y).abs() < 0.01, "{p:?}");
        }
        assert!(bend(a, a, 200.0, 10.0).is_none());
    }
}
