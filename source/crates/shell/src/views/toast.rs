//! A notification, on its own at the top of the screen.
use crate::state::*;
use crate::ui::*;
use flip_compose::painter::{Shared, TextStyle};
use flip_compose::Align;
use flip_core::color::Color;
use flip_core::i18n::tr;
use flip_core::rect;

const FACE: f32 = 38.0;
/// What is left and right of the words.
const SIDES: (f32, f32) = (72.0, 48.0);
const BODY: f32 = 12.5;

/// Who says it, what, and the rest. Some programs send only the rest.
fn words(n: &flip_platform::notify::Note) -> (&str, String) {
    let body = n.body.replace('\n', " · ");
    if n.title.is_empty() {
        (&n.body, String::new())
    } else {
        (&n.title, body)
    }
}
/// How wide the words are, and how high the body is: two lines at most.
fn measure(sh: &Shared, n: &flip_platform::notify::Note) -> (f32, f32) {
    let (title, body) = words(n);
    let w = sh.measure(title, 14.0, 600, None).0.max(sh.measure(&body, BODY, 400, None).0).ceil().clamp(200.0, 320.0) + 2.0;
    let line = sh.measure("A", BODY, 400, None).1;
    (w, if body.is_empty() { 0.0 } else { sh.measure(&body, BODY, 400, Some(w)).1.min(line * 2.0).ceil() + 1.0 })
}
pub fn size(st: &State, sh: &Shared) -> (f32, f32) {
    let (w, h) = st.toast.as_ref().map_or((200.0, 0.0), |t| measure(sh, &t.note));
    (SIDES.0 + w + SIDES.1, 62.0 + h)
}
pub fn draw(ui: &mut Ui) {
    let Some(Toast { note: n, to, .. }) = &ui.st.toast else { return };
    let (c, a) = (ui.c, ui.p.area());
    let (title, body) = words(n);
    let act = match to {
        To::Sender => Act::NoteOpen(n.id),
        To::Thread(id) => Act::Agent(id.clone()),
    };
    ui.spot(a, &format!("{}: {}. {}", n.app, n.title, n.body), 14.0, act).alt = Act::NoteDismiss(n.id);
    // The hinge it hangs from.
    for x in [18.0, a.right() - 42.0] {
        ui.p.fill(rect(x, 0.0, 24.0, 3.5), 1.5, c.flip);
    }
    let face = rect(18.0, a.cy() - FACE / 2.0 + 2.0, FACE, FACE);
    match Color::parse(&n.body) {
        _ if !n.aumid.is_empty() || n.face.is_some() => ui.sender(n, face),
        Some(picked) => ui.p.fill(face.center(32.0, 32.0), 9.0, picked),
        None if n.app == flip_core::APP => ui.p.mark(face.center(34.0, 34.0), c.accent, c.flip),
        None => ui.p.icon(g::BELL, face, 21.0, c.dim),
    }
    let (w, h) = measure(ui.p.shared(), n);
    ui.text(&n.app, rect(SIDES.0, 13.0, w, 15.0), 11.0, 600, c.dim);
    ui.text(title, rect(SIDES.0, 28.0, w, 21.0), 14.0, 600, c.text);
    if h > 0.0 {
        ui.p.text(&body, rect(SIDES.0, 50.0, w, h), TextStyle { wrap: true, ..Ui::style(BODY, 400, c.text.alpha(0.8), Align::Left) });
    }
    ui.icon_button(rect(a.right() - 40.0, 14.0, 28.0, 28.0), g::CLOSE, tr("Dismiss"), Act::NoteDismiss(n.id));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_grows_with_its_words_but_not_without_end() {
        let sh = flip_compose::Gfx::fonts().unwrap();
        let look = flip_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        let mut of = |title: &str, body: &str| {
            let note = flip_platform::notify::Note { id: 1, app: "Mail".into(), aumid: String::new(), title: title.into(), body: body.into(), at: 0, face: None, link: None, waits: false };
            st.toast = Some(Toast { note, until: std::time::Instant::now(), to: To::Sender });
            size(&st, &sh)
        };
        let (none, one, many) = (of("Hello", ""), of("Hello", "One line"), of("Hello", &"many words ".repeat(80)));
        assert!(none.1 < one.1 && one.1 < many.1 && many.1 < 110.0, "{none:?} {one:?} {many:?}");
        assert!(none.0 < many.0 && many.0 < 460.0);
        assert_eq!(of("", "Only this"), of("Only this", ""));
    }
}
