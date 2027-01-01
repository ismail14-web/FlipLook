//! Quick settings: what the status island grows into.
use super::bar::{battery_glyph, net_glyph, percent, volume_glyph};
use crate::state::*;
use crate::ui::*;
use flip_core::i18n::tr;
use flip_core::{rect, Rect};
use flip_platform::power::Mode;
use std::rc::Rc;

const W: f32 = 384.0;
/// The first page is a desk: two long faders, what they belong to, and a row of keys.
const DESK: f32 = 548.0;
const LINE: f32 = 46.0;
const KEYBOARD: f32 = 56.0;
const PAD: f32 = 16.0;
const TRAY_COLS: usize = 12;

fn tray(st: &State) -> Vec<usize> {
    st.tray.iter().enumerate().filter(|(_, i)| i.available()).map(|(i, _)| i).collect()
}

fn tray_label(st: &State, i: usize) -> String {
    let tip = &st.tray[i].tip;
    if tip.is_empty() {
        tr("App in the background").to_string()
    } else {
        tip.replace(['\r', '\n'], " ")
    }
}

pub(super) fn toggle_pin(key: String) -> Act {
    Act::Set(Rc::new(move |cfg| cfg.bar.toggle_tray_pin(&key)))
}

pub(super) fn tray_icon(ui: &mut Ui, i: usize, q: Rect) {
    let tip = tray_label(ui.st, i);
    let s = ui.spot(q, &tip, 11.0, Act::Tray(i));
    s.alt = Act::TrayMenu(i);
    s.tip = Some(tip);
    ui.picture(&IconRef::File(format!("tray:{i}")), q.center(16.0, 16.0));
}
fn brightness(st: &State, ctx: Ctx) -> Option<&flip_platform::power::Screen> {
    st.screens.iter().find(|s| s.monitor == ctx.monitor)
}

#[test]
fn brightness_never_controls_a_different_screen() {
    let look = flip_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
    let mut st = State::new(Default::default(), look);
    let ctx = Ctx { apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
    st.screens.push(flip_platform::power::Screen { monitor: 2, level: 0.5 });
    assert!(brightness(&st, ctx).is_none());
    st.screens.push(flip_platform::power::Screen { monitor: 1, level: 0.3 });
    assert_eq!(brightness(&st, ctx).unwrap().level, 0.3);
}

/// How long the faders are: as tall as what stands next to them.
fn faders(st: &State) -> f32 {
    4.0 * LINE + 3.0 * 6.0 + if st.layouts.len() > 1 { 6.0 + KEYBOARD } else { 0.0 }
}

pub fn size(st: &State, ctx: Ctx, q: Quick) -> (f32, f32) {
    let h = match q {
        Quick::Main => {
            let n = tray(st).len();
            // One place is for the button that pins them.
            let rows = if n > 0 { (n + 1).div_ceil(TRAY_COLS) as f32 } else { 0.0 };
            PAD * 2.0 + 36.0 + 10.0 + faders(st) + 10.0 + 46.0 + if n > 0 { 10.0 + rows * 42.0 } else { 0.0 }
        }
        Quick::Wifi | Quick::Bluetooth => 440.0,
        Quick::Tray => (PAD * 2.0 + 48.0 + tray(st).len().max(1) as f32 * 46.0).min(500.0),
        Quick::Sound => (PAD * 2.0 + 48.0 + 28.0 + st.sound.devices.len() as f32 * 44.0 + 44.0 + session_height(st)).min(620.0),
        Quick::Power => PAD * 2.0 + 48.0 + if st.battery.is_some() { 76.0 } else { 0.0 } + if st.mode.is_some() { 28.0 + 40.0 + 12.0 } else { 0.0 } + 28.0 + st.plans.len() as f32 * 42.0 + 44.0,
    };
    (if q == Quick::Main { DESK } else { W }, h.min(ctx.h - 24.0))
}

pub fn draw(ui: &mut Ui, q: Quick) {
    let a = ui.p.area().inset(PAD, PAD);
    match q {
        Quick::Main => main(ui, a),
        Quick::Tray => {
            let mut a = a;
            head(ui, &mut a, tr("Show on the bar"), None);
            let n = tray(ui.st).len();
            if n == 0 {
                ui.center(tr("No tray icons"), a, 13.0, 400, ui.c.dim);
            } else {
                ui.out.body = Some((a, n as f32 * 46.0));
            }
        }
        Quick::Wifi => wifi(ui, a),
        Quick::Bluetooth => bluetooth(ui, a),
        Quick::Sound => {
            let mut a = a;
            head(ui, &mut a, tr("Sound"), None);
            let st = ui.st;
            ui.out.body = Some((a, 28.0 + st.sound.devices.len() as f32 * 44.0 + 44.0 + session_height(st)));
        }
        Quick::Power => power(ui, a),
    }
}

fn head(ui: &mut Ui, a: &mut Rect, title: &str, switch: Option<(bool, Act)>) {
    let mut h = a.cut_top(36.0);
    a.cut_top(12.0);
    ui.icon_button(h.cut_left(34.0).center(32.0, 32.0), g::BACK, tr("Back"), Act::Open(What::Quick(Quick::Main)));
    h.cut_left(8.0);
    if let Some((on, act)) = switch {
        ui.toggle(h.cut_right(46.0), 0.0, 12.0, on, title, act);
    }
    ui.text(title, h, 15.0, 600, ui.c.text);
}

/// A line of the desk: its lamp, its name, how it stands. All of it switches, the arrow leads further.
fn line(ui: &mut Ui, r: Rect, glyph: char, title: &str, sub: &str, on: bool, act: Act, more: Act) {
    let c = ui.c;
    ui.p.fill(r, 11.0, c.card);
    ui.spot(r, &format!("{title}: {sub}"), 11.0, act).role = Role::Toggle(on);
    let mut a = r.inset(8.0, 0.0);
    let i = a.cut_left(30.0).center(30.0, 30.0);
    ui.p.fill(i, 8.0, if on { c.accent } else { c.track });
    ui.p.icon(glyph, i, 14.5, if on { c.on_accent } else { c.text });
    a.cut_left(11.0);
    let b = a.cut_right(24.0);
    ui.p.icon(g::RIGHT, b, 11.0, c.dim);
    ui.spot(rect(b.x - 6.0, r.y, r.right() - b.x + 6.0, r.h), &format!("{title}: {}", tr("more")), 11.0, more);
    a.cut_right(6.0);
    let w = ui.p.measure(title, 13.5, 600).min(a.w * 0.6) + 2.0;
    ui.text(title, a.cut_left(w), 13.5, 600, c.text);
    a.cut_left(12.0);
    ui.right(sub, a, 12.5, 400, c.dim);
}

pub fn mode_name(m: Mode) -> &'static str {
    match m {
        Mode::Efficiency => tr("Efficiency"),
        Mode::Balanced => tr("Balanced"),
        Mode::Performance => tr("Performance"),
    }
}

fn network(ui: &mut Ui, r: Rect) {
    let n = &ui.st.net;
    let name = if n.name.is_empty() { tr("Not connected") } else { &n.name };
    let list = Act::Open(What::Quick(Quick::Wifi));
    match n.wifi {
        Some(on) if n.wireless || n.name.is_empty() => {
            line(ui, r, if on { net_glyph(ui.st) } else { g::WIFI[0] }, "Wi-Fi", if on { name } else { tr("Off") }, on, Act::Wifi(!on), list)
        }
        w => {
            let act = if w.is_some() { list } else { Act::Url("ms-settings:network".into()) };
            line(ui, r, net_glyph(ui.st), tr("Network"), name, n.online, act.clone(), act)
        }
    }
}
fn blue(ui: &mut Ui, r: Rect) {
    let n = &ui.st.net;
    let bt = n.bluetooth.unwrap_or(false);
    let sub = match n.devices.iter().find(|d| d.connected) {
        _ if n.bluetooth.is_none() => tr("Not available"),
        _ if !bt => tr("Off"),
        Some(d) => &d.name,
        None => tr("On"),
    };
    line(ui, r, g::BLUETOOTH, "Bluetooth", sub, bt, Act::Bluetooth(!bt), Act::Open(What::Quick(Quick::Bluetooth)));
}
fn sound(ui: &mut Ui, r: Rect) {
    let s = &ui.st.sound;
    let out = s.devices.iter().find(|d| d.id == s.device);
    let glyph = if out.is_some_and(|d| d.headphones) { g::HEADPHONES } else { g::SPEAKER };
    line(ui, r, glyph, tr("Sound"), out.map_or(tr("No output"), |d| &d.name), !s.muted && out.is_some(), Act::Mute, Act::Open(What::Quick(Quick::Sound)));
}
fn plan(ui: &mut Ui, r: Rect) {
    let st = ui.st;
    let name = st.mode.map(mode_name).or(st.plans.iter().find(|p| p.active).map(|p| p.name.as_str())).unwrap_or("");
    let saver = st.battery.is_some_and(|b| b.saver) || st.mode == Some(Mode::Efficiency);
    let open = Act::Open(What::Quick(Quick::Power));
    line(ui, r, if saver { g::LEAF } else { g::SPEED }, tr("Power"), name, saver, open.clone(), open);
}
/// A key for every language that can be typed in, the one in use lit.
fn keyboard(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    ui.p.fill(r, 11.0, c.card);
    let mut a = r.inset(8.0, 0.0);
    let i = a.cut_left(30.0).center(30.0, 30.0);
    ui.p.fill(i, 8.0, c.track);
    ui.p.icon(g::KEYBOARD, i, 14.5, c.text);
    a.cut_left(11.0);
    let n = st.layouts.len() as f32;
    let w = ((a.w * 0.62 + 6.0) / n - 6.0).min(50.0);
    for l in st.layouts.iter().rev() {
        let (q, on) = (a.cut_right(w).center(w, 38.0), l.id == st.layout);
        a.cut_right(6.0);
        if on {
            ui.p.fill(q, 8.0, c.accent);
        } else {
            card(ui.p, &c, q, 8.0);
        }
        ui.center(&l.code, q, 14.0, 600, if on { c.on_accent } else { c.digit() });
        let s = ui.spot(q, &l.name, 8.0, Act::Keyboard(l.id));
        s.role = Role::Radio(on);
        s.tip = Some(l.name.clone());
    }
    ui.text(tr("Keyboard"), rect(a.x, a.cy() - 18.0, a.w, 18.0), 13.5, 600, c.text);
    let now = st.layouts.iter().find(|l| l.id == st.layout).map_or("", |l| &l.name);
    ui.text(now, rect(a.x, a.cy() + 1.0, a.w, 16.0), 11.5, 400, c.dim);
}

fn main(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let mut top = a.cut_top(36.0);
    ui.icon_button(top.cut_right(36.0), g::POWER, tr("Power"), Act::Open(What::Menu(Menu::Power)));
    ui.icon_button(top.cut_right(36.0), g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::General)));
    ui.icon_button(top.cut_right(36.0), g::LOCK, tr("Lock"), Act::Session(Session::Lock));
    if let Some(b) = &st.battery {
        ui.p.icon(battery_glyph(b), top.cut_left(28.0), 20.0, c.text);
        top.cut_left(6.0);
        let now = flip_core::i18n::percent(b.percent);
        ui.text(&now, top.cut_left(ui.p.measure(&now, 20.0, 600) + 10.0), 20.0, 600, c.text);
        let left = b.minutes.map(|m| flip_core::i18n::span(m as i64 * 60)).unwrap_or_default();
        ui.text(&left, top, 13.0, 400, c.dim);
    } else if let Some(m) = st.in_use.microphone.first() {
        ui.p.icon(g::MIC, top.cut_left(20.0), 14.0, c.warn);
        top.cut_left(6.0);
        ui.text(&tr("{} is listening").replace("{}", &st.app_name(m)), top, 12.5, 400, c.dim);
    }
    a.cut_top(10.0);

    let mut desk = a.cut_top(faders(st));
    let v = if st.sound.muted { 0.0 } else { st.sound.volume };
    ui.fader(desk.cut_left(62.0), v, volume_glyph(st), tr("Volume"), Slide::Volume);
    desk.cut_left(8.0);
    // Not every screen lets itself be dimmed.
    if let Some(s) = brightness(st, ui.ctx) {
        ui.fader(desk.cut_left(62.0), s.level, g::SUN, tr("Brightness"), Slide::Brightness(s.monitor));
        desk.cut_left(8.0);
    }
    for draw in [network, blue, sound, plan] {
        draw(ui, desk.cut_top(LINE));
        desk.cut_top(6.0);
    }
    if st.layouts.len() > 1 {
        keyboard(ui, desk.cut_top(KEYBOARD));
    }
    a.cut_top(10.0);
    shortcuts(ui, a.cut_top(46.0));

    let icons = tray(st);
    if icons.is_empty() {
        return;
    }
    a.cut_top(10.0);
    let places = icons.iter().map(|i| Some(*i)).chain([None]).collect::<Vec<_>>();
    for row in places.chunks(TRAY_COLS) {
        for (i, r) in row.iter().zip(a.cut_top(42.0).columns(TRAY_COLS, 0.0)) {
            match i {
                Some(i) => tray_icon(ui, *i, r.center(38.0, 38.0)),
                None => ui.icon_button(r.center(38.0, 38.0), g::PIN, tr("Pin icons"), Act::Open(What::Quick(Quick::Tray))).tip = Some(tr("Pin icons").into()),
            }
        }
    }
}

/// Keys without words; they say what they are when they are pointed at.
fn shortcuts(ui: &mut Ui, a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let focus = st.timer.as_ref().is_some_and(|t| t.focus);
    let keys: [(char, &str, Option<bool>, Act); 8] = [
        (g::BELL, tr("Quiet"), Some(st.cfg.alerts.do_not_disturb), Act::Set(Rc::new(|c| c.alerts.do_not_disturb ^= true))),
        (g::FOCUS, tr("Focus"), Some(focus), if focus { Act::TimerStop } else { Act::Focus }),
        (if c.dark { g::MOON } else { g::SUN }, if c.dark { tr("Dark") } else { tr("Light") }, Some(c.dark), {
            let dark = c.dark;
            Act::Set(Rc::new(move |c| c.look.theme = if dark { flip_core::config::Theme::Light } else { flip_core::config::Theme::Dark }))
        }),
        (g::PICTURE, tr("Screenshot"), None, Act::Snip),
        (g::PICKER, tr("Colour picker"), None, Act::ColorPicker),
        (g::NIGHT, tr("Night light"), None, Act::Url("ms-settings:nightlight".into())),
        (g::CAST, tr("Cast"), None, Act::Url("ms-settings-connectabledevices:devicediscovery".into())),
        (g::ACCESS, tr("Accessibility"), None, Act::Url("ms-settings:easeofaccess".into())),
    ];
    for ((glyph, name, on, act), r) in keys.into_iter().zip(a.columns(8, 6.0)) {
        let lit = on == Some(true);
        ui.p.fill(r, 11.0, if lit { c.accent } else { c.card });
        ui.p.icon(glyph, r, 17.0, if lit { c.on_accent } else { c.text });
        let s = ui.spot(r, name, 11.0, act);
        s.tip = Some(name.into());
        if let Some(v) = on {
            s.role = Role::Toggle(v);
        }
    }
}

fn wifi(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    let on = st.net.wifi.unwrap_or(false);
    head(ui, &mut a, "Wi-Fi", st.net.wifi.map(|on| (on, Act::Wifi(!on))));
    let mut foot = a.cut_bottom(36.0);
    if on {
        let refresh = foot.cut_left(132.0);
        foot.cut_left(8.0);
        if st.net.scanning {
            ui.button(refresh, None, tr("Refreshing…"), Kind::Quiet, Act::None).glow = None;
        } else {
            ui.button(refresh, Some(g::REFRESH), tr("Refresh"), Kind::Normal, Act::RefreshWifi);
        }
    }
    ui.button(foot, None, tr("Network settings"), Kind::Normal, Act::Url("ms-settings:network-wifi".into()));
    a.cut_bottom(10.0);
    if !on {
        ui.empty(a, g::WIFI[0], tr("Wi-Fi is off"), "");
    } else if st.net.blocked {
        ui.empty(rect(a.x, a.y, a.w, a.h - 40.0), g::PLACE, tr("Windows hides the network list"), tr("Allow location access for desktop apps"));
        ui.button(rect(a.cx() - 90.0, a.bottom() - 110.0, 180.0, 34.0), None, tr("Open settings"), Kind::Normal, Act::Url("ms-settings:privacy-location".into()));
    } else if st.net.networks.is_empty() {
        ui.empty(a, g::WIFI[4], tr("Looking for networks…"), "");
    } else {
        let ask = st.wifi_ask.is_some() as u8 as f32 * 46.0;
        ui.out.body = Some((a, st.net.networks.len() as f32 * 48.0 + ask));
    }
}

fn bluetooth(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    let on = st.net.bluetooth.unwrap_or(false);
    head(ui, &mut a, "Bluetooth", st.net.bluetooth.map(|on| (on, Act::Bluetooth(!on))));
    let foot = a.cut_bottom(36.0);
    ui.button(foot, Some(g::ADD), tr("Devices"), Kind::Normal, Act::Url("ms-settings:bluetooth".into()));
    a.cut_bottom(10.0);
    if !on {
        ui.empty(a, g::BLUETOOTH, tr("Bluetooth is off"), "");
    } else if st.net.devices.is_empty() {
        ui.empty(a, g::BLUETOOTH, tr("No paired devices"), "");
    } else {
        ui.out.body = Some((a, st.net.devices.len() as f32 * 48.0));
    }
}

fn power(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    head(ui, &mut a, tr("Power"), None);
    if let Some(b) = &st.battery {
        let mut r = a.cut_top(64.0);
        a.cut_top(12.0);
        ui.card(r);
        r = r.inset(16.0, 0.0);
        let ring = r.cut_left(44.0);
        let col = if b.percent <= 15 && !b.plugged { c.bad } else { c.good };
        ui.p.ring(ring.cx(), ring.cy(), 18.0, 4.5, b.percent as f32 / 100.0, col, c.track);
        r.cut_left(12.0);
        ui.text(&flip_core::i18n::percent(b.percent), rect(r.x, r.cy() - 21.0, r.w, 22.0), 17.0, 600, c.text);
        let sub = if b.charging {
            tr("Charging").to_string()
        } else if b.plugged {
            tr("Plugged in").to_string()
        } else {
            b.minutes.map_or(tr("On battery").to_string(), |m| tr("{} left").replace("{}", &flip_core::i18n::span(m as i64 * 60)))
        };
        ui.text(&sub, rect(r.x, r.cy() + 2.0, r.w, 18.0), 12.5, 400, c.dim);
    }
    if let Some(m) = st.mode {
        ui.text(tr("Mode"), a.cut_top(28.0).inset(4.0, 0.0), 12.5, 600, c.dim);
        let items: Vec<_> = [Mode::Efficiency, Mode::Balanced, Mode::Performance].into_iter().map(|x| (mode_name(x).to_string(), x == m, Act::Mode(x))).collect();
        ui.segments(a.cut_top(40.0), &items);
        a.cut_top(12.0);
    }
    ui.text(tr("Plan"), a.cut_top(28.0).inset(4.0, 0.0), 12.5, 600, c.dim);
    for p in &st.plans {
        let r = a.cut_top(42.0).inset(0.0, 2.0);
        choice(ui, r, &p.name, p.active, Act::Plan(p.id));
    }
    a.cut_top(8.0);
    ui.button(a.cut_top(36.0), None, tr("Power settings"), Kind::Normal, Act::Url("ms-settings:powersleep".into()));
}

fn choice(ui: &mut Ui, r: Rect, label: &str, on: bool, act: Act) {
    let c = ui.c;
    ui.p.fill(r, 12.0, if on { c.accent.alpha(0.22) } else { c.card });
    let mut a = r.inset(14.0, 0.0);
    if on {
        ui.p.icon(g::CHECK, a.cut_right(20.0), 13.0, c.accent);
    }
    ui.text(label, a, 13.0, if on { 600 } else { 400 }, c.text);
    ui.spot(r, label, 12.0, act).role = Role::Radio(on);
}

pub fn body(ui: &mut Ui, q: Quick) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    match q {
        Quick::Tray => {
            for i in tray(st) {
                let r = a.cut_top(46.0).inset(0.0, 2.0);
                let key = st.tray[i].pin_key.clone();
                let label = tray_label(st, i);
                let on = st.cfg.bar.tray_pins.contains(&key);
                ui.p.fill(r, 13.0, c.card);
                ui.toggle(r, 12.0, 13.0, on, &label, toggle_pin(key));
                let mut row = r.inset(12.0, 0.0);
                ui.picture(&IconRef::File(format!("tray:{i}")), row.cut_left(22.0).center(16.0, 16.0));
                row.cut_left(10.0);
                row.cut_right(54.0);
                ui.text(&label, row, 13.0, 500, c.text);
            }
        }
        Quick::Wifi => {
            for w in &st.net.networks {
                let r = a.cut_top(48.0).inset(0.0, 2.0);
                let ask = w.secure && !w.known;
                ui.spot(r, &w.ssid, 12.0, if w.connected { Act::Disconnect } else { Act::Connect(w.ssid.clone(), ask) }).role = Role::Radio(w.connected);
                let mut r = r.inset(12.0, 0.0);
                ui.p.icon(g::WIFI[(w.signal as usize / 25).clamp(1, 4)], r.cut_left(20.0), 16.0, if w.connected { c.accent } else { c.text });
                r.cut_left(12.0);
                if w.secure {
                    ui.p.icon(g::LOCK, r.cut_right(18.0), 11.0, c.faint);
                }
                if w.connected {
                    ui.text(&w.ssid, rect(r.x, r.y + 4.0, r.w, 20.0), 13.0, 600, c.text);
                    ui.text(tr("Connected"), rect(r.x, r.y + 22.0, r.w, 16.0), 11.5, 400, c.dim);
                } else if st.net.failed.as_deref() == Some(&w.ssid) {
                    ui.text(&w.ssid, rect(r.x, r.y + 4.0, r.w, 20.0), 13.0, 400, c.text);
                    ui.text(tr("Could not connect"), rect(r.x, r.y + 22.0, r.w, 16.0), 11.5, 400, c.warn);
                } else {
                    ui.text(&w.ssid, r, 13.0, 400, c.text);
                }
                if st.wifi_ask.as_deref() == Some(&w.ssid) {
                    let mut f = a.cut_top(46.0).inset(0.0, 4.0);
                    ui.button(f.cut_right(90.0), None, tr("Connect"), Kind::Primary, Act::Submit(Field::WifiPassword));
                    f.cut_right(8.0);
                    ui.field(f, Field::WifiPassword, tr("Password"), Some(g::KEY), 13.0);
                }
            }
        }
        Quick::Bluetooth => {
            for d in &st.net.devices {
                let mut r = a.cut_top(48.0).inset(12.0, 2.0);
                ui.p.icon(g::BLUETOOTH, r.cut_left(20.0), 15.0, if d.connected { c.accent } else { c.dim });
                r.cut_left(12.0);
                if let Some(b) = d.battery {
                    ui.right(&flip_core::i18n::percent(b), r.cut_right(44.0), 12.5, 600, c.dim);
                }
                ui.text(&d.name, rect(r.x, r.y + 4.0, r.w, 20.0), 13.0, 600, c.text);
                ui.text(if d.connected { tr("Connected") } else { tr("Paired") }, rect(r.x, r.y + 22.0, r.w, 16.0), 11.5, 400, c.dim);
            }
        }
        Quick::Sound => {
            ui.text(tr("Play through"), a.cut_top(28.0).inset(4.0, 0.0), 12.5, 600, c.dim);
            for d in &st.sound.devices {
                let r = a.cut_top(44.0).inset(0.0, 2.0);
                choice(ui, r, &d.name, d.id == st.sound.device, Act::Output(d.id.clone()));
            }
            a.cut_top(12.0);
            ui.text(tr("Apps"), a.cut_top(28.0).inset(4.0, 0.0), 12.5, 600, c.dim);
            a.cut_top(4.0);
            sessions(ui, a);
        }
        _ => {}
    }
}

fn session_height(st: &State) -> f32 {
    st.sound.sessions.len().max(1) as f32 * 56.0
}

fn sessions(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    if st.sound.sessions.is_empty() {
        ui.text(tr("Nothing is playing"), a.cut_top(40.0).inset(4.0, 0.0), 13.0, 400, c.faint);
    }
    for s in &st.sound.sessions {
        let mut r = a.cut_top(56.0).inset(4.0, 2.0);
        let name = if s.exe.is_empty() { tr("System sounds").to_string() } else { st.app_name(&s.exe) };
        let i = r.cut_left(32.0).center(30.0, 30.0);
        if s.exe.is_empty() {
            ui.p.icon(g::SPEAKER, i, 18.0, c.dim);
        } else {
            ui.picture(&IconRef::App(s.exe.clone()), i);
        }
        ui.spot(i, &format!("{} {name}", if s.muted { tr("Unmute") } else { tr("Mute") }), 9.0, Act::MuteApp(s.exe.clone(), !s.muted)).role = Role::Toggle(s.muted);
        r.cut_left(12.0);
        let mut top = r.cut_top(24.0);
        ui.right(&if s.muted { tr("Muted").to_string() } else { percent(s.volume) }, top.cut_right(64.0), 11.5, 400, c.dim);
        ui.text(&name, top, 12.5, 600, c.text);
        let line = r.cut_top(18.0);
        let v = if s.muted { 0.0 } else { s.volume };
        let b = rect(line.x, line.cy() - 3.0, line.w, 6.0);
        ui.p.fill(b, 3.0, c.track);
        ui.p.fill(rect(b.x, b.y, (b.w * v).max(6.0), 6.0), 3.0, c.accent);
        ui.p.circle(b.x + 6.0 + (b.w - 12.0) * v, b.cy(), 7.0, c.accent.mix(c.text, 0.35));
        let s = ui.spot(line, &name, 0.0, Act::Slide(Slide::App(s.exe.clone())));
        s.role = Role::Slider;
        s.glow = None;
        s.value = v;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_is_a_key_for_every_language() {
        let look = flip_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        let ctx = Ctx { apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
        let layout = |id: isize, code: &str| flip_platform::typing::Layout { id, code: code.into(), name: code.into() };
        st.layouts = vec![layout(1, "FR")];
        let one = size(&st, ctx, Quick::Main).1;
        st.layouts.push(layout(2, "AR"));
        assert!(size(&st, ctx, Quick::Main).1 > one, "one language needs no keys");
    }
}
