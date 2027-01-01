//! Colours: the accent taken from the wallpaper and the palettes built from it.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

pub const fn rgb(hex: u32) -> Color {
    Color { r: ((hex >> 16) & 255) as f32 / 255.0, g: ((hex >> 8) & 255) as f32 / 255.0, b: (hex & 255) as f32 / 255.0, a: 1.0 }
}

impl Color {
    pub const WHITE: Color = rgb(0xffffff);
    pub const BLACK: Color = rgb(0);
    pub const fn alpha(self, a: f32) -> Color {
        Color { a, ..self }
    }
    pub fn mix(self, o: Color, t: f32) -> Color {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Color { r: m(self.r, o.r), g: m(self.g, o.g), b: m(self.b, o.b), a: m(self.a, o.a) }
    }
    pub fn luminance(self) -> f32 {
        let f = |c: f32| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
        0.2126 * f(self.r) + 0.7152 * f(self.g) + 0.0722 * f(self.b)
    }
    pub fn contrast(self, o: Color) -> f32 {
        let (a, b) = (self.luminance(), o.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
    pub fn hsl(self) -> (f32, f32, f32) {
        let (mx, mn) = (self.r.max(self.g).max(self.b), self.r.min(self.g).min(self.b));
        let (l, d) = ((mx + mn) / 2.0, mx - mn);
        if d < 1e-5 {
            return (0.0, 0.0, l);
        }
        let s = d / (1.0 - (2.0 * l - 1.0).abs()).max(1e-5);
        let h = if mx == self.r {
            ((self.g - self.b) / d).rem_euclid(6.0)
        } else if mx == self.g {
            (self.b - self.r) / d + 2.0
        } else {
            (self.r - self.g) / d + 4.0
        };
        (h * 60.0, s.min(1.0), l)
    }
    pub fn from_hsl(h: f32, s: f32, l: f32) -> Color {
        let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
        let hp = h.rem_euclid(360.0) / 60.0;
        let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
        let (r, g, b) = match hp as u32 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        let m = l - c / 2.0;
        Color { r: r + m, g: g + m, b: b + m, a: 1.0 }
    }
    /// `0xrrggbb`
    pub fn code(self) -> u32 {
        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
        q(self.r) << 16 | q(self.g) << 8 | q(self.b)
    }
    pub fn hex(self) -> String {
        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!("#{:02x}{:02x}{:02x}", q(self.r), q(self.g), q(self.b))
    }
    pub fn parse(s: &str) -> Option<Color> {
        let h = s.trim().trim_start_matches('#');
        (h.len() == 6).then(|| u32::from_str_radix(h, 16).ok()).flatten().map(rgb)
    }
}

/// The hue covering the most of an image, weighted towards colours that read as colours.
/// `None` for a grey image.
pub fn accent(rgba: &[u8]) -> Option<Color> {
    let mut w = [0f32; 36];
    let mut sum = [(0f32, 0f32, 0f32); 36];
    let mut n = 0f32;
    for p in rgba.as_chunks::<4>().0.iter().filter(|p| p[3] > 128) {
        let c = Color { r: p[0] as f32 / 255.0, g: p[1] as f32 / 255.0, b: p[2] as f32 / 255.0, a: 1.0 };
        let (h, s, l) = c.hsl();
        n += 1.0;
        let k = s * (1.0 - (2.0 * l - 1.0).abs()).powf(0.7);
        if k < 0.06 {
            continue;
        }
        let i = (h / 10.0) as usize % 36;
        w[i] += k;
        sum[i].0 += c.r * k;
        sum[i].1 += c.g * k;
        sum[i].2 += c.b * k;
    }
    let smooth = |i: usize| w[i] + 0.6 * (w[(i + 1) % 36] + w[(i + 35) % 36]);
    let i = (0..36).max_by(|&a, &b| smooth(a).total_cmp(&smooth(b)))?;
    if w[i] < n * 0.004 || w[i] == 0.0 {
        return None;
    }
    let c = Color { r: sum[i].0 / w[i], g: sum[i].1 / w[i], b: sum[i].2 / w[i], a: 1.0 };
    Some(vivid(c))
}

/// Same hue, in the range where it works as an accent on dark and light glass.
pub fn vivid(c: Color) -> Color {
    let (h, s, l) = c.hsl();
    readable(Color::from_hsl(h, s.clamp(0.55, 0.85), l.clamp(0.58, 0.68)))
}
/// The blue of the Majorelle garden, the colour FlipLook has on its own.
pub const MAJORELLE: Color = rgb(0x7566ff);

/// The colour that goes with an accent, from the other side of the wheel: saffron with the blue. A grey one
/// only gets lighter or darker.
pub fn flip(c: Color) -> Color {
    let (h, s, l) = c.hsl();
    if s < 0.12 {
        return Color::from_hsl(h, s, if l > 0.5 { l * 0.72 } else { l * 1.5 });
    }
    Color::from_hsl(h + 154.0, s.max(0.95), 0.6)
}
/// Same colour, only lighter where it would be lost on dark glass. A grey one stays grey.
pub fn readable(mut out: Color) -> Color {
    // Blues and violets look darker than their lightness says.
    for _ in 0..8 {
        if out.contrast(rgb(0x131318)) >= 5.0 {
            break;
        }
        out = out.mix(Color::WHITE, 0.08);
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    pub text: Color,
    pub dim: Color,
    pub faint: Color,
    pub card: Color,
    /// Buttons and the empty part of sliders, rings and switches.
    pub track: Color,
    /// What fields and pickers sit in, and what lies on top there: the chosen item.
    pub well: Color,
    pub raised: Color,
    /// Under the pointer.
    pub glow: Color,
    pub line: Color,
    pub accent: Color,
    /// The other side of the accent: with it on the edge of the glass, in the mark and behind the app in front.
    pub flip: Color,
    pub on_accent: Color,
    /// What a tile is made of, above and below its hinge. Panels are all of the lower one.
    pub tint: (Color, Color),
    /// The same for a card with a digit on it.
    pub flap: (Color, Color),
    pub rim: Color,
    pub good: Color,
    pub warn: Color,
    pub bad: Color,
}

impl Palette {
    /// `body`: how much of what is behind a tile it hides, 1 for all of it.
    pub fn new(dark: bool, accent: Color, body: f32) -> Self {
        let (h, _, _) = accent.hsl();
        let ink = |s: f32, l: f32| Color::from_hsl(h, s, l);
        if dark {
            Self {
                dark,
                text: rgb(0xf5f1e8),
                dim: rgb(0xf5f1e8).alpha(0.66),
                faint: rgb(0xf5f1e8).alpha(0.42),
                card: Color::WHITE.alpha(0.055),
                track: Color::WHITE.alpha(0.11),
                well: Color::BLACK.alpha(0.28),
                raised: Color::WHITE.alpha(0.15),
                glow: Color::WHITE.alpha(0.065),
                line: Color::WHITE.alpha(0.09),
                accent,
                flip: flip(accent),
                on_accent: if accent.contrast(Color::WHITE) >= 3.4 { Color::WHITE } else { rgb(0x101014) },
                tint: (ink(0.17, 0.145).alpha(body), ink(0.20, 0.095).alpha(body)),
                flap: (ink(0.16, 0.225), ink(0.18, 0.165)),
                rim: Color::WHITE.alpha(0.10),
                good: rgb(0x4ade80),
                warn: rgb(0xfb923c),
                bad: rgb(0xff6b6b),
            }
        } else {
            let mut accent = accent;
            while accent.contrast(Color::WHITE) < 4.5 {
                accent = accent.mix(Color::BLACK, 0.06);
            }
            Self {
                dark,
                text: rgb(0x1b1a22),
                dim: rgb(0x1b1a22).alpha(0.68),
                faint: rgb(0x1b1a22).alpha(0.48),
                card: Color::WHITE.alpha(0.72),
                track: rgb(0x2a2438).alpha(0.10),
                well: rgb(0x2a2438).alpha(0.07),
                raised: Color::WHITE,
                glow: Color::BLACK.alpha(0.045),
                line: Color::BLACK.alpha(0.09),
                accent,
                flip: flip(accent),
                on_accent: Color::WHITE,
                tint: (rgb(0xfdfaf3).alpha(body), rgb(0xf0ebdf).alpha(body)),
                flap: (ink(0.18, 0.26), ink(0.20, 0.20)),
                rim: Color::BLACK.alpha(0.10),
                good: rgb(0x16a34a),
                warn: rgb(0xb45309),
                bad: rgb(0xdc2626),
            }
        }
    }
    /// The digits on a flap: paper, on ink in either theme.
    pub fn digit(&self) -> Color {
        rgb(0xf5f1e8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hsl_round_trip() {
        for c in [0x336699, 0xffcc00, 0x10ff80, 0x7f7f7f, 0xd76689] {
            let (h, s, l) = rgb(c).hsl();
            assert_eq!(Color::from_hsl(h, s, l).hex(), rgb(c).hex());
        }
    }
    #[test]
    fn a_dull_colour_becomes_readable_and_keeps_its_hue() {
        let c = readable(rgb(0x7b797d));
        assert!(c.contrast(rgb(0x131318)) >= 5.0);
        assert!(c.hsl().1 < 0.1, "grey stays grey");
        assert_eq!(readable(Color::WHITE), Color::WHITE);
    }
    #[test]
    fn accent_follows_the_image() {
        let img = |hex: u32, n: usize| [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255].repeat(n);
        let mut px = img(0x808080, 600);
        px.extend(img(0xd05070, 300));
        px.extend(img(0x3060c0, 100));
        let (h, ..) = accent(&px).unwrap().hsl();
        assert!(!(20.0..=330.0).contains(&h), "{h}");
        assert_eq!(accent(&img(0x404040, 100)), None);
        assert_eq!(accent(&[]), None);
    }
    #[test]
    fn text_is_readable_on_every_accent() {
        for h in (0..360).step_by(15) {
            for dark in [true, false] {
                let p = Palette::new(dark, vivid(Color::from_hsl(h as f32, 0.9, 0.4)), 1.0);
                for ground in [p.tint.0, p.tint.1] {
                    assert!(p.text.contrast(ground) > 7.0);
                }
                assert!(p.digit().contrast(p.flap.0) > 7.0);
                assert!(p.on_accent.contrast(p.accent) > 3.0, "hue {h} dark {dark}: {}", p.on_accent.contrast(p.accent));
            }
        }
    }
}
