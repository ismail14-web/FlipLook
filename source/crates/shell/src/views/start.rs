//! Start and search are one panel: typing turns the first into the second.
use crate::state::*;
use crate::ui::*;
use flip_core::i18n::tr;
use flip_core::{rect, Rect};

const W: f32 = 800.0;
const PAD: f32 = 18.0;
/// The side with who is here, what was open and the way out.
const SIDE: f32 = 206.0;
const COLS: usize = 5;
const TILE: f32 = 88.0;
/// All apps, as a list of three columns.
const NAMES: usize = 3;
const NAME: f32 = 40.0;
pub const ROWS: usize = 7;
const ROW: f32 = 50.0;
/// The card next to the results: its picture, names and button, and a line for everything else that can be done.
const CARD: f32 = 198.0;
const LINE: f32 = 34.0;

/// What is pinned in Start: the user's choice, or else the taskbar's pins.
pub fn pinned(st: &State) -> Vec<String> {
    match &st.cfg.bar.start_pins {
        Some(p) => p.clone(),
        None => st.pins().to_vec(),
    }
}
/// The apps listed below the pins.
fn listed(st: &State) -> &[flip_platform::apps::App] {
    if st.cfg.search.all_apps {
        &st.apps
    } else {
        &[]
    }
}
fn searching(st: &State) -> bool {
    !st.draft(Field::Search).trim().is_empty()
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    if searching(st) {
        let list = (st.results.len().min(ROWS) as f32 * ROW).max(CARD + 3.0 * LINE);
        // Enough for any of them, so that it stays as it is while going through the list.
        let list = st.results.iter().take(ROWS).map(|h| CARD + h.more.len() as f32 * LINE).fold(list, f32::max);
        return (W.min(ctx.w - 24.0), PAD + 48.0 + 12.0 + list + 12.0 + 20.0 + PAD);
    }
    (W.min(ctx.w - 24.0), 604.0f32.min(ctx.h - 24.0))
}

pub fn draw(ui: &mut Ui) {
    let st = ui.st;
    let mut a = ui.p.area().inset(PAD, PAD);
    if !searching(st) {
        side(ui, a.cut_left(SIDE));
        a.cut_left(PAD);
    }
    ui.field(a.cut_top(48.0), Field::Search, tr("Search apps, files and the web"), Some(g::SEARCH), 15.0);
    a.cut_top(12.0);
    if searching(st) {
        return results(ui, a);
    }
    let all = listed(st).len();
    let h = 28.0 + pinned(st).len().div_ceil(COLS).max(1) as f32 * TILE + if all > 0 { 36.0 + all.div_ceil(NAMES) as f32 * NAME } else { 0.0 };
    ui.out.body = Some((a, h));
}

fn side(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    ui.card(r);
    let mut a = r.inset(8.0, 10.0);
    let mut me = a.cut_top(44.0);
    ui.spot(me, tr("Account settings"), 9.0, Act::Url("ms-settings:yourinfo".into()));
    me.cut_left(6.0);
    let pic = me.cut_left(32.0).center(32.0, 32.0);
    let name = if st.cfg.general.name.is_empty() { &st.user } else { &st.cfg.general.name };
    ui.p.fill(pic, 9.0, c.accent);
    ui.center(&name.chars().next().unwrap_or('F').to_uppercase().collect::<String>(), pic, 18.0, 600, c.on_accent);
    me.cut_left(10.0);
    ui.text(name, me, 13.5, 600, c.text);
    let line = |ui: &mut Ui, r: Rect, l: &str, act: Act| {
        let q = r.inset(0.0, 1.0);
        ui.spot(q, l, 9.0, act);
        let mut t = q.inset(10.0, 0.0);
        let i = t.cut_left(20.0);
        t.cut_left(9.0);
        ui.text(l, t, 12.5, 400, c.text);
        i
    };
    for (gl, l, act) in [
        // Behind a menu, so that no single click turns the computer off.
        (g::POWER, tr("Power"), Act::Open(What::Menu(Menu::Power))),
        (g::LOCK, tr("Lock"), Act::Session(Session::Lock)),
        (g::SETTINGS, tr("Windows settings"), Act::Url("ms-settings:".into())),
    ] {
        let i = line(ui, a.cut_bottom(38.0), l, act);
        ui.p.icon(gl, i, 15.0, c.dim);
    }
    if recent(st) > 0 {
        a.cut_top(8.0);
        ui.text(tr("Recent"), a.cut_top(28.0).inset(10.0, 0.0), 12.5, 600, c.dim);
        for (name, path) in &st.recent[..recent(st).min((a.h / 38.0) as usize)] {
            let i = line(ui, a.cut_top(38.0), name, Act::Url(path.clone()));
            if let Some(s) = ui.out.spots.last_mut() {
                s.alt = Act::Open(What::Menu(Menu::File(path.clone())));
            }
            ui.picture(&IconRef::File(path.clone()), i.center(20.0, 20.0));
        }
    }
}
fn recent(st: &State) -> usize {
    if st.cfg.search.recent {
        st.recent.len().min(8)
    } else {
        0
    }
}

fn face(st: &State, id: &str) -> IconRef {
    IconRef::App(st.cfg.bar.icons.get(id).map_or(id, |s| s.as_str()).into())
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    ui.text(tr("Pinned"), a.cut_top(28.0).inset(4.0, 0.0), 12.5, 600, c.dim);
    let pins = pinned(st);
    if pins.is_empty() {
        ui.text(tr("Right-click an app to pin it here"), a.cut_top(TILE).inset(4.0, 0.0), 13.0, 400, c.faint);
    }
    for row in pins.chunks(COLS) {
        for (id, r) in row.iter().zip(a.cut_top(TILE).columns(COLS, 8.0)) {
            let name = st.app_name(id);
            let q = rect(r.x, r.y, r.w, r.h - 8.0);
            ui.card(q);
            ui.spot(q, &name, ROUND, Act::Launch(id.clone())).alt = Act::Open(What::Menu(Menu::StartApp(id.clone())));
            ui.picture(&face(st, id), rect(q.cx() - 17.0, q.y + 11.0, 34.0, 34.0));
            ui.center(&name, rect(q.x + 6.0, q.bottom() - 28.0, q.w - 12.0, 20.0), 12.0, 400, c.text);
        }
    }
    // The list takes a moment after the start.
    if !listed(st).is_empty() {
        a.cut_top(4.0);
        ui.text(tr("All apps"), a.cut_top(32.0).inset(4.0, 0.0), 12.5, 600, c.dim);
    }
    for row in listed(st).chunks(NAMES) {
        for (app, r) in row.iter().zip(a.cut_top(NAME).columns(NAMES, 6.0)) {
            let q = r.inset(0.0, 1.0);
            ui.spot(q, &app.name, 9.0, Act::Launch(app.id.clone())).alt = Act::Open(What::Menu(Menu::StartApp(app.id.clone())));
            let mut t = q.inset(8.0, 0.0);
            ui.picture(&face(st, &app.id), t.cut_left(24.0).center(24.0, 24.0));
            t.cut_left(10.0);
            ui.text(&app.name, t, 12.5, 400, c.text);
        }
    }
}

fn results(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let mut foot = a.cut_bottom(20.0);
    for (key, what) in [("Enter", tr("Open")), ("Ctrl + Enter", tr("As administrator")), ("↑ ↓", tr("Choose")), ("Esc", tr("Close"))] {
        let w = ui.p.measure(key, 11.0, 600) + 12.0;
        let k = foot.cut_left(w);
        ui.p.fill(k, 6.0, c.track);
        ui.center(key, k, 11.0, 600, c.dim);
        foot.cut_left(7.0);
        let w = ui.p.measure(what, 11.5, 400) + 18.0;
        ui.text(what, foot.cut_left(w), 11.5, 400, c.faint);
    }
    a.cut_bottom(12.0);
    let mut side = a.cut_right(a.w * 0.4);
    a.cut_right(14.0);
    if st.results.is_empty() {
        ui.empty(a, g::SEARCH, tr("Nothing found"), st.draft(Field::Search));
        return;
    }
    for (i, h) in st.results.iter().take(ROWS).enumerate() {
        let r = a.cut_top(ROW);
        let q = r.inset(0.0, 1.5);
        if i == st.selected {
            ui.out.ring = Some((q, 9.0));
        }
        let s = ui.spot(q, &format!("{}. {}", h.title, h.kind), 9.0, Act::Result(i));
        s.role = Role::Radio(i == st.selected);
        s.alt = match (&h.act, &h.icon) {
            (Act::Launch(id), _) => Act::Open(What::Menu(Menu::StartApp(id.clone()))),
            (_, IconRef::File(p)) => Act::Open(What::Menu(Menu::File(p.clone()))),
            _ => Act::None,
        };
        let mut r = q.inset(10.0, 0.0);
        ui.picture(&h.icon, r.cut_left(30.0).center(28.0, 28.0));
        r.cut_left(12.0);
        let w = ui.p.measure(h.kind, 11.5, 400) + 4.0;
        ui.right(h.kind, r.cut_right(w), 11.5, 400, c.faint);
        r.cut_right(8.0);
        if h.sub.is_empty() {
            ui.text(&h.title, r, 13.5, 600, c.text);
        } else {
            ui.text(&h.title, rect(r.x, r.y + 5.0, r.w, 20.0), 13.5, 600, c.text);
            ui.text(&h.sub, rect(r.x, r.y + 24.0, r.w, 17.0), 11.5, 400, c.dim);
        }
    }
    let Some(h) = st.results.get(st.selected) else { return };
    ui.card(side);
    side = side.inset(14.0, 16.0);
    let file = matches!(h.icon, IconRef::File(_));
    let pic = side.cut_top(if file { 76.0 } else { 62.0 });
    match &h.icon {
        IconRef::File(p) => ui.picture(&IconRef::File(format!("preview:{p}")), pic.center(110.0, 72.0)),
        i => ui.picture(i, pic.center(58.0, 58.0)),
    }
    side.cut_top(10.0);
    ui.center(&h.title, side.cut_top(24.0), 16.0, 600, c.text);
    ui.center(if h.sub.is_empty() { h.kind } else { &h.sub }, side.cut_top(20.0), 12.0, 400, c.dim);
    side.cut_top(12.0);
    ui.button(side.cut_top(36.0), None, tr("Open"), Kind::Primary, Act::Result(st.selected));
    for (gl, l, act) in &h.more {
        if side.h < LINE {
            break;
        }
        side.cut_top(2.0);
        let mut r = side.cut_top(32.0);
        let bad = *gl == g::DELETE;
        ui.spot(r, l, 10.0, act.clone());
        r.cut_left(10.0);
        ui.p.icon(*gl, r.cut_left(18.0), 14.0, if bad { c.bad } else { c.dim });
        r.cut_left(10.0);
        ui.text(l, r, 13.0, 400, if bad { c.bad } else { c.text });
    }
}
