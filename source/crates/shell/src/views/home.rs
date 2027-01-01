//! The board, like the one in a railway station: a line of cards, the week, one list of everything, and a strip at the bottom.
use super::bar::{clock, clock_width, degrees, digits, greeting, music_color, sky_glyph};
use crate::state::*;
use crate::ui::*;
use flip_compose::Align;
use flip_core::date::{countdown, minutes, Date};
use flip_core::i18n::{capital, long_date, tr, weekday_short};
use flip_core::stash::StashKind;
use flip_core::{rect, Rect};

const PAD: f32 = 18.0;
const GAP: f32 = 12.0;
const W: f32 = 900.0;
/// The line of cards.
const HEAD: f32 = 112.0;
const WEEK: f32 = 64.0;
const KEYS: f32 = 36.0;
const STRIP: f32 = 60.0;

fn tabs(st: &State) -> Vec<Tab> {
    let h = &st.cfg.home;
    [(h.calendar || h.todo, Tab::Todo), (h.notifications, Tab::Notes), (h.stash, Tab::Stash)].into_iter().filter(|t| t.0).map(|t| t.1).collect()
}
/// The tab on show; the chosen one may have been switched off.
fn tab(st: &State) -> Option<Tab> {
    let t = tabs(st);
    t.iter().copied().find(|x| *x == st.tab).or(t.first().copied())
}
/// Weeks of the month that is open, or just one.
fn weeks(st: &State) -> (Date, usize) {
    let from = if st.month { Date::new(st.day.y, st.day.m, 1) } else { st.day };
    let first = from.week_start(st.cfg.general.week_starts_monday);
    (first, if st.month { ((from.days() - first.days()) as usize + from.month_len() as usize).div_ceil(7) } else { 1 })
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let h = &st.cfg.home;
    let mut tall = 2.0 * PAD + HEAD + GAP + KEYS;
    if h.calendar {
        tall += WEEK + GAP;
    }
    if tab(st).is_some() {
        tall += GAP + 250.0;
    }
    if h.media || h.timer {
        tall += GAP + STRIP;
    }
    (W.min(ctx.w - 24.0), tall.min(ctx.h - 24.0))
}

pub fn draw(ui: &mut Ui) {
    let h = ui.st.cfg.home.clone();
    let mut a = ui.p.area().inset(PAD, PAD);
    line(ui, a.cut_top(HEAD));
    a.cut_top(GAP);
    if h.calendar {
        let (first, n) = weeks(ui.st);
        let tall = if ui.st.month { 22.0 + n as f32 * 30.0 } else { WEEK };
        days(ui, a.cut_top(tall), first, n);
        a.cut_top(GAP);
    }
    if h.media || h.timer {
        strip(ui, a.cut_bottom(STRIP));
        a.cut_bottom(GAP);
    }
    keys(ui, a.cut_top(KEYS));
    a.cut_top(GAP);
    list(ui, a);
}

/// What day it is, the time, and the weather, all on cards of the same line.
fn line(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let half = digits(st).1;
    let wide = clock_width(HEAD) + if half.is_some() { 40.0 } else { 0.0 };
    let side = (r.w - wide) / 2.0 - 16.0;
    let mid = rect(r.x + side + 16.0, r.y, wide, r.h);
    clock(ui, mid);
    if let Some(half) = half {
        ui.text(half, rect(mid.right() - 34.0, r.bottom() - 30.0, 34.0, 26.0), 18.0, 600, c.dim);
    }
    let today = st.today();
    let left = rect(r.x, r.y, side, r.h);
    hinged(ui, left);
    let q = left.inset(18.0, 0.0);
    ui.text(&capital(flip_core::i18n::weekday(today.weekday())), rect(q.x, q.y + 13.0, q.w, 40.0), 28.0, 600, c.digit());
    ui.text(&flip_core::i18n::day_month(today), rect(q.x, q.cy() + 6.0, q.w, 22.0), 15.0, 400, c.digit().alpha(0.78));
    ui.text(&greeting(st), rect(q.x, q.cy() + 27.0, q.w, 20.0), 12.5, 400, c.digit().alpha(0.55));
    let right = rect(r.right() - side, r.y, side, r.h);
    hinged(ui, right);
    let q = right.inset(18.0, 0.0);
    let Some(w) = &st.weather else {
        ui.p.icon(g::PLACE, rect(q.x, q.y + 20.0, 24.0, 24.0), 20.0, c.digit().alpha(0.6));
        ui.text(tr("Weather"), rect(q.x, q.cy() + 6.0, q.w, 22.0), 15.0, 400, c.digit().alpha(0.78));
        ui.spot(right, tr("Weather"), ROUND, Act::Open(What::Settings(Page::Feeds)));
        return;
    };
    let now = degrees(st, w.temp);
    ui.text(&now, rect(q.x, q.y + 11.0, q.w - 44.0, 42.0), 32.0, 600, c.digit());
    ui.center(sky_glyph(w.sky, w.day), rect(q.right() - 46.0, q.y + 8.0, 46.0, 46.0), 30.0, 400, c.digit());
    if let Some((_, low, high, _)) = w.days.first() {
        ui.text(&format!("{} / {}", degrees(st, *high), degrees(st, *low)), rect(q.x, q.cy() + 6.0, q.w, 22.0), 15.0, 400, c.digit().alpha(0.78));
    }
    ui.text(st.cfg.weather.town.as_ref().map_or("", |t| &t.name), rect(q.x, q.cy() + 27.0, q.w, 20.0), 12.5, 400, c.digit().alpha(0.55));
    ui.spot(right, tr("Weather"), ROUND, Act::Toggle(What::Weather)).detail = now;
}
/// A wide card of the same make as those of the clock.
fn hinged(ui: &mut Ui, r: Rect) {
    card(ui.p, &ui.c, r, 15.0);
}

/// The week as a row of tickets, or the whole month.
fn days(ui: &mut Ui, mut a: Rect, first: Date, weeks: usize) {
    let (st, c) = (ui.st, ui.c);
    let step = |n: i64| Act::Day(if st.month { st.day.add_months(n as i32) } else { st.day.add(n * 7) });
    ui.icon_button(a.cut_left(30.0).inset(0.0, 8.0), g::LEFT, tr("Earlier"), step(-1));
    ui.icon_button(a.cut_right(30.0).inset(0.0, 8.0), g::RIGHT, tr("Later"), step(1));
    a = a.inset(6.0, 0.0);
    let today = st.today();
    if st.month {
        for (i, r) in a.cut_top(22.0).columns(7, 6.0).into_iter().enumerate() {
            ui.center(weekday_short(first.add(i as i64).weekday()).trim_end_matches('.'), r, 11.0, 400, c.faint);
        }
    }
    for week in 0..weeks {
        for (i, r) in a.cut_top(if st.month { 30.0 } else { WEEK }).columns(7, 6.0).into_iter().enumerate() {
            let d = first.add((week * 7 + i) as i64);
            let (on, r) = (d == st.day, if st.month { r.inset(0.0, 1.5) } else { r });
            ui.p.fill(r, if st.month { 7.0 } else { 11.0 }, if on { c.accent } else { c.card });
            if d == today && !on {
                ui.p.stroke(r.inset(0.75, 0.75), if st.month { 7.0 } else { 11.0 }, 1.5, c.accent);
            }
            let (strong, weak) = match on {
                true => (c.on_accent, c.on_accent.alpha(0.75)),
                false if st.month && d.m != st.day.m => (c.faint, c.faint),
                false => (c.text, c.dim),
            };
            let n = st.agenda(d).len().min(4);
            let dots = |ui: &mut Ui, x: f32, y: f32| {
                for k in 0..n {
                    ui.p.circle(x + k as f32 * 6.0, y, 1.8, if on { c.on_accent } else { c.flip });
                }
            };
            if st.month {
                ui.center(&d.d.to_string(), r, 13.0, 600, strong);
                dots(ui, r.right() - 8.0 - n as f32 * 6.0, r.cy());
            } else {
                let q = r.inset(12.0, 0.0);
                ui.text(&d.d.to_string(), rect(q.x, q.y + 8.0, 40.0, 30.0), 23.0, 600, strong);
                ui.right(weekday_short(d.weekday()).trim_end_matches('.'), rect(q.x + 34.0, q.y + 12.0, q.w - 34.0, 20.0), 12.5, 400, weak);
                dots(ui, q.x + 3.0, q.bottom() - 13.0);
            }
            ui.spot(r, &long_date(d), 11.0, Act::Day(d)).role = Role::Radio(on);
        }
    }
}

/// What the list shows on one side, and what everything else is reached by on the other.
fn keys(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    ui.icon_button(a.cut_right(36.0), g::POWER, tr("Power"), Act::Open(What::Menu(Menu::Power)));
    ui.icon_button(a.cut_right(36.0), g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::General)));
    a.cut_right(6.0);
    // In its own words, so that it can be found by whoever cannot read the rest.
    let name = flip_core::i18n::find(flip_core::i18n::language_code()).map_or("", |l| l.name());
    let w = ui.p.measure(name, 13.0, 600) + 50.0;
    ui.button(a.cut_right(w), Some(g::LANGUAGE), name, Kind::Normal, Act::Open(What::Menu(Menu::Language))).detail = tr("Language").into();
    a.cut_right(6.0);
    if st.cfg.home.calendar {
        let month = flip_core::i18n::month_year(st.day);
        let w = ui.p.measure(&month, 13.0, 600) + 50.0;
        ui.button(a.cut_right(w), Some(g::CALENDAR), &month, Kind::Quiet, Act::Month).role = Role::Toggle(st.month);
        a.cut_right(6.0);
    }
    let on = tab(st);
    for t in tabs(st) {
        let (glyph, name, n) = match t {
            Tab::Todo => (g::TODO, if st.day == st.today() || !st.cfg.home.calendar { tr("Today").to_string() } else { flip_core::i18n::day_month(st.day) }, entries(st).len()),
            Tab::Notes => (g::BELL, tr("Notifications").into(), st.notes.len()),
            Tab::Stash => (g::STASH, tr("Stash").into(), st.stash.items.len()),
        };
        let (on, w) = (on == Some(t), ui.p.measure(&name, 13.5, 600));
        let count = if n > 0 { n.min(99).to_string() } else { String::new() };
        let more = if n > 0 { ui.p.measure(&count, 12.0, 600) + 10.0 } else { 0.0 };
        let r = a.cut_left((w + more + 50.0).min(a.w));
        a.cut_left(6.0);
        if on {
            ui.p.fill(r, 10.0, c.raised);
            ui.p.fill(rect(r.x + 14.0, r.bottom() - 4.0, r.w - 28.0, 2.5), 1.25, c.flip);
        }
        let mut q = r.inset(13.0, 0.0);
        ui.p.icon(glyph, q.cut_left(15.0), 14.0, if on { c.text } else { c.dim });
        q.cut_left(7.0);
        ui.text(&name, q.cut_left(w + 1.0), 13.5, if on { 600 } else { 400 }, if on { c.text } else { c.dim });
        ui.right(&count, q, 12.0, 600, if on { c.flip } else { c.faint });
        ui.spot(r, &if n > 0 { format!("{name}, {n}") } else { name.clone() }, 10.0, Act::Tab(t)).role = Role::Radio(on);
    }
    if st.day != st.today() && on == Some(Tab::Todo) {
        let w = ui.p.measure(tr("Today"), 13.0, 600) + 24.0;
        ui.button(a.cut_left(w).inset(0.0, 3.0), None, tr("Today"), Kind::Normal, Act::Day(st.today()));
    }
}

/// A line of the day: something at a time, or something to be done.
enum Entry {
    Event(Planned),
    Todo(usize),
}
type Planned = (i64, i64, String, String, Option<usize>);
/// The day in order: what has its time, then what only has to be done.
fn entries(st: &State) -> Vec<Entry> {
    let h = &st.cfg.home;
    let plans = if h.calendar { st.agenda(st.day) } else { vec![] };
    let todos = if h.todo && (st.day == st.today() || !h.calendar) { 0..st.todos.len() } else { 0..0 };
    plans.into_iter().map(Entry::Event).chain(todos.map(Entry::Todo)).collect()
}

fn list(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    let Some(on) = tab(st) else { return };
    ui.card(a);
    a = a.inset(12.0, 10.0);
    let n = match on {
        Tab::Stash => st.stash.items.len(),
        Tab::Notes => st.notes.len(),
        Tab::Todo => {
            let today = st.day == st.today();
            let hint = if today { tr("Add to today: lunch 13:00") } else { tr("Add to this day: lunch 13:00") };
            ui.field(a.cut_bottom(38.0), if today && st.cfg.home.todo { Field::Todo } else { Field::Agenda }, hint, Some(g::ADD), 13.0);
            a.cut_bottom(8.0);
            entries(st).len()
        }
    };
    if n > 0 {
        let extra = if on == Tab::Todo { 0.0 } else { 34.0 };
        ui.out.body = Some((a, n as f32 * ROW + extra));
        return;
    }
    match on {
        Tab::Stash => ui.empty(a, g::STASH, tr("Nothing here yet"), tr("What you copy waits here for you")),
        Tab::Todo => ui.empty(a, g::CALENDAR, tr("Nothing planned"), tr("Write down what you must not forget")),
        Tab::Notes if st.notes_denied => {
            ui.empty(rect(a.x, a.y, a.w, a.h - 40.0), g::BELL, tr("Windows is not sharing notifications"), tr("Allow access in Windows settings"));
            let b = rect(a.cx() - 80.0, a.cy() + 30.0, 160.0, 34.0);
            ui.button(b, None, tr("Open settings"), Kind::Normal, Act::Url("ms-settings:privacy-notifications".into()));
        }
        Tab::Notes => ui.empty(a, g::BELL, tr("No notifications"), tr("Enjoy the quiet")),
    }
}

/// Every line has the same columns: when, a picture, what, where from, and how to get rid of it.
const ROW: f32 = 42.0;
const WHEN: f32 = 74.0;

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let Some(t) = tab(st) else { return };
    let mut a = ui.p.area();
    let line = |ui: &mut Ui, a: &mut Rect, when: &str, lit: bool| {
        let r = a.cut_top(ROW);
        ui.p.fill(rect(r.x + 4.0, r.bottom() - 1.0, r.w - 8.0, 1.0), 0.0, c.line);
        let mut q = r.inset(8.0, 0.0);
        ui.text(when, q.cut_left(WHEN), 14.5, 600, if lit { c.flip } else { c.faint });
        (rect(r.x, r.y + 1.0, r.w, ROW - 3.0), q)
    };
    match t {
        Tab::Todo => {
            let today = st.today();
            for e in entries(st) {
                match e {
                    Entry::Event((start, end, title, place, own)) => {
                        let all_day = end - start >= 86400 || minutes(start) == 0 && (own.is_some() || end > start && minutes(end) == 0);
                        let past = if all_day { st.day < today } else { end.max(start) < st.now };
                        let when = if all_day { tr("All day").to_string() } else { flip_core::date::clock(minutes(start), st.h24()) };
                        let (_, mut q) = line(ui, &mut a, &when, !past);
                        if let Some(k) = own {
                            ui.icon_button(q.cut_right(30.0).center(28.0, 28.0), g::CLOSE, tr("Delete"), Act::EventDelete(k));
                        }
                        let soon = start - st.now;
                        if !all_day && (1..43200).contains(&soon) {
                            let left = tr("in {}").replace("{}", &flip_core::i18n::span(soon));
                            ui.right(&left, q.cut_right(110.0).inset(6.0, 0.0), 12.0, 600, c.dim);
                        }
                        if !place.is_empty() {
                            let r = q.cut_right(q.w * 0.36);
                            ui.text(&place, r, 12.5, 400, c.faint);
                            q.cut_right(10.0);
                        }
                        ui.text(&title, q, 14.0, 400, if past { c.dim } else { c.text });
                    }
                    Entry::Todo(i) => {
                        let Some(t) = st.todos.get(i) else { continue };
                        let (hit, mut q) = line(ui, &mut a, "", false);
                        ui.spot(hit, &t.text, 9.0, Act::TodoDone(i)).role = Role::Toggle(t.done);
                        let b = rect(hit.x + 9.0, hit.cy() - 9.0, 18.0, 18.0);
                        if t.done {
                            ui.p.fill(b, 5.0, c.accent);
                            ui.p.icon(g::CHECK, b, 11.0, c.on_accent);
                        } else {
                            ui.p.stroke(b, 5.0, 1.6, c.faint);
                        }
                        ui.icon_button(q.cut_right(30.0).center(28.0, 28.0), g::CLOSE, tr("Delete"), Act::TodoDelete(i));
                        ui.text(&t.text, q, 14.0, 400, if t.done { c.faint } else { c.text });
                    }
                }
            }
        }
        Tab::Stash => {
            for i in &st.stash.items {
                let (hit, mut q) = line(ui, &mut a, &ago(st, i.at), false);
                let title = super::clips::title(i);
                let s = ui.spot(hit, &format!("{}: {title}", tr("Copy")), 9.0, Act::StashCopy(i.id));
                s.alt = Act::Open(What::Menu(Menu::Stash(i.id)));
                s.take = Some(i.id);
                super::clips::tile(ui, i, q.cut_left(30.0).center(30.0, 30.0), 8.0);
                q.cut_left(12.0);
                ui.icon_button(q.cut_right(30.0).center(28.0, 28.0), g::CLOSE, tr("Delete"), Act::StashDelete(i.id));
                if i.pinned {
                    ui.p.icon(g::PIN, q.cut_right(24.0), 12.0, c.accent);
                }
                if let StashKind::Code { .. } = i.kind {
                    ui.text(&super::clips::about(i), q.cut_right(q.w * 0.36), 12.5, 400, c.faint);
                }
                ui.text(&title, q, 14.0, 400, c.text);
            }
            let [more, clear] = a.center(a.w.min(340.0), 28.0).columns(2, 8.0)[..] else { return };
            ui.button(more, None, tr("Show everything"), Kind::Quiet, Act::Open(What::Clips));
            ui.button(clear, None, tr("Clear everything"), Kind::Quiet, Act::StashClear);
        }
        Tab::Notes => {
            for n in &st.notes {
                let (hit, mut q) = line(ui, &mut a, &ago(st, n.at), false);
                ui.spot(hit, &format!("{}: {}. {}", n.app, n.title, n.body), 9.0, Act::NoteOpen(n.id));
                ui.sender(n, q.cut_left(30.0).center(26.0, 26.0));
                q.cut_left(12.0);
                ui.icon_button(q.cut_right(30.0).center(28.0, 28.0), g::CLOSE, tr("Dismiss"), Act::NoteDismiss(n.id));
                q.cut_right(8.0);
                let title = q.cut_left(q.w * 0.34);
                ui.text(&n.title, title, 13.5, 600, c.text);
                q.cut_left(12.0);
                let body = if n.body.is_empty() { n.app.clone() } else { n.body.replace('\n', " ") };
                ui.p.text(&body, q, flip_compose::TextStyle { size: 12.5, weight: 400, align: Align::Left, color: c.dim, wrap: false });
            }
            ui.button(a.center(170.0, 28.0), None, tr("Clear everything"), Kind::Quiet, Act::NotesClear);
        }
    }
}

/// What is running: the music and the timer.
fn strip(ui: &mut Ui, mut a: Rect) {
    let h = &ui.st.cfg.home;
    if h.timer {
        let r = if h.media { a.cut_right((a.w * 0.44).max(350.0)) } else { a };
        timer(ui, r);
        a.cut_right(GAP);
    }
    if h.media {
        media(ui, a);
    }
}

fn media(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    ui.card(r);
    let Some(t) = &st.track else {
        let mut q = r.inset(18.0, 0.0);
        ui.p.icon(g::SPEAKER, q.cut_left(22.0), 18.0, c.faint);
        q.cut_left(12.0);
        return ui.text(tr("Nothing is playing"), q, 13.0, 400, c.dim);
    };
    let tint = music_color(st);
    let open = player_target(st, &t.app);
    let mut a = r.inset(8.0, 8.0);
    let cover = a.cut_left(a.h);
    match &st.cover {
        Some(k) => ui.p.image(&k.1, cover, 8.0, 1.0),
        None => {
            ui.p.fill(cover, 8.0, c.track);
            ui.picture(&IconRef::App(t.app.clone()), cover.center(26.0, 26.0));
        }
    }
    a.cut_left(12.0);
    use flip_platform::media::Cmd;
    if t.sources > 1 {
        ui.icon_button(a.cut_right(30.0).center(28.0, 28.0), g::CAST, tr("Another player"), Act::Media(Cmd::Other));
    }
    transport_keys(ui, a.cut_right(108.0), 36.0, t.playing, t.can_prev.then_some(Cmd::Prev), Some(Cmd::Toggle), t.can_next.then_some(Cmd::Next));
    a.cut_right(12.0);
    if let Some(act) = open {
        ui.spot(rect(cover.x, cover.y, a.right() - cover.x, 24.0), tr("Open"), 8.0, act).detail = t.title.clone();
    }
    let artist = if t.artist.is_empty() { tr("Unknown artist") } else { &t.artist };
    let mut line = a.cut_bottom(18.0);
    let w = (ui.p.measure(&t.title, 14.0, 600) + 10.0).min(a.w * 0.66);
    ui.text(&t.title, a.cut_left(w), 14.0, 600, c.text);
    ui.text(artist, a, 12.5, 400, c.dim);
    if t.duration > 0.0 {
        let (now, all) = (countdown(t.now() as i64), countdown(t.duration as i64));
        let w = ui.p.measure(&all, 11.5, 400).ceil() + 2.0;
        ui.text(&now, line.cut_left(w), 11.5, 400, c.dim);
        ui.right(&all, line.cut_right(w), 11.5, 400, c.dim);
        let line = line.inset(10.0, 0.0);
        let v = (t.now() / t.duration) as f32;
        let bar = rect(line.x, line.cy() - 2.0, line.w, 4.0);
        ui.p.fill(bar, 2.0, c.track);
        ui.p.fill(rect(bar.x, bar.y, (bar.w * v).max(4.0), 4.0), 2.0, tint);
        if t.can_seek {
            ui.p.fill(rect(bar.x + bar.w * v - 2.0, bar.cy() - 7.0, 4.0, 14.0), 2.0, tint.mix(c.text, 0.3));
            let s = ui.spot(line, tr("Position"), 0.0, Act::Slide(Slide::Seek));
            s.role = Role::Slider;
            s.glow = None;
            s.value = v;
        }
    }
}

fn player_target(st: &State, source: &str) -> Option<Act> {
    if source.is_empty() {
        return None;
    }
    let windows = st.wins.iter().filter_map(|w| Some((st.owner.get(&w.hwnd)?.as_str(), w.aumid.as_str(), w.exe.as_str())));
    if let Some(id) = flip_core::tasks::media_owner(source, windows) {
        return Some(Act::App(id.to_owned()));
    }
    let apps: Vec<(&str, &str)> = st.apps.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
    let idx = flip_core::tasks::match_app(source, source, &apps)?;
    Some(Act::Launch(st.apps[idx].id.clone()))
}

pub(super) fn transport_keys(
    ui: &mut Ui,
    keys: Rect,
    step: f32,
    playing: bool,
    prev: Option<flip_platform::media::Cmd>,
    toggle: Option<flip_platform::media::Cmd>,
    next: Option<flip_platform::media::Cmd>,
) {
    let c = ui.c;
    let m = keys.center(32.0 + 2.0 * step, 32.0);
    let [mut p, k, mut n] = [0.0, step, 2.0 * step].map(|x| rect(m.x + x, m.y, 32.0, 32.0));
    // Players look the same in every language.
    if ui.p.mirror {
        std::mem::swap(&mut p, &mut n);
    }
    if let Some(cmd) = prev {
        ui.icon_button(p, g::PREV, tr("Previous"), Act::Media(cmd));
    }
    if let Some(cmd) = toggle {
        ui.p.fill(k, 9.0, c.accent);
        ui.p.icon(if playing { g::PAUSE } else { g::PLAY }, k, 14.0, c.on_accent);
        ui.spot(k, if playing { tr("Pause") } else { tr("Play") }, 9.0, Act::Media(cmd));
    }
    if let Some(cmd) = next {
        ui.icon_button(n, g::NEXT, tr("Next"), Act::Media(cmd));
    }
}

fn timer(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    ui.card(r);
    let mut a = r.inset(12.0, 12.0);
    if let Some(t) = &st.timer {
        let left = t.left().as_secs_f32();
        let ring = a.cut_left(34.0);
        ui.p.ring(ring.cx(), ring.cy(), 13.0, 3.2, left / t.total.max(1) as f32, c.flip, c.track);
        a.cut_left(10.0);
        ui.text(&countdown(left.ceil() as i64), a.cut_left(88.0), 21.0, 600, c.text);
        ui.icon_button(a.cut_right(34.0), g::CLOSE, tr("End"), Act::TimerStop);
        a.cut_right(4.0);
        let (gl, l) = if t.paused.is_some() { (g::PLAY, tr("Resume")) } else { (g::PAUSE, tr("Pause")) };
        ui.icon_button(a.cut_right(34.0), gl, l, Act::TimerPause);
        ui.text(if t.focus { tr("Focus: alerts are quiet") } else { tr("Timer") }, a, 12.5, 400, c.dim);
        return;
    }
    let focus = format!("{} {}", tr("Focus"), st.cfg.home.focus_minutes);
    let w = (ui.p.measure(&focus, 13.0, 600) + 40.0).min(132.0);
    ui.button(a.cut_right(w), Some(g::FOCUS), &focus, Kind::Primary, Act::Focus);
    a.cut_right(6.0);
    for n in [15, 5] {
        ui.button(a.cut_right(36.0), None, &format!("{n}′"), Kind::Normal, Act::Timer(n * 60)).label = format!("{} {n} {}", tr("Timer"), tr("min"));
        a.cut_right(6.0);
    }
    ui.spot(a, tr("Set a timer"), 10.0, Act::Field(Field::Timer)).role = Role::Field;
    ui.p.icon(g::TIMER, a.cut_left(20.0), 15.0, c.dim);
    a.cut_left(6.0);
    ui.edit(a, Field::Timer, tr("Timer: 1h 30…"), 12.0);
}

pub fn ago(st: &State, utc: i64) -> String {
    let s = (super::bar::utc(st) - utc).max(0);
    match s {
        0..=59 => tr("now").into(),
        60..=3599 => format!("{} {}", s / 60, tr("min")),
        3600..=86399 => format!("{} {}", s / 3600, tr("h")),
        _ => flip_core::i18n::plural((s / 86400) as u64, "day", "days"),
    }
}

