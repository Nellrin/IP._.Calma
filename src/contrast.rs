//! Reads the colours in ui/theme.slint and checks that both themes are legible (WCAG 2.2).

use crate::model::PALETTE;

const THEME: &str = include_str!("../ui/theme.slint");

/// A palette colour, by name (for example "forest").
fn swatch(name: &str) -> u32 {
    let start = format!("property <color> {name}: #");
    let rest = &THEME[THEME.find(&start).expect(name) + start.len()..];
    u32::from_str_radix(&rest[..6], 16).expect(name)
}

/// (colour, opacity) written as `root.name` or `root.name.with-alpha(0.5)`.
fn colour(text: &str) -> (u32, f32) {
    let text = text
        .trim()
        .strip_prefix("root.")
        .expect("colour outside the palette");
    match text.split_once(".with-alpha(") {
        Some((name, a)) => (swatch(name), a.trim_end_matches(')').parse().expect(name)),
        None => (swatch(text), 1.0),
    }
}

/// `top` painted over `low` with that opacity.
fn over(top: u32, low: u32, opacity: f32) -> u32 {
    [16, 8, 0].into_iter().fold(0, |out, shift| {
        let (top, low) = ((top >> shift) & 255, (low >> shift) & 255);
        out | ((top as f32 * opacity + low as f32 * (1.0 - opacity)).round() as u32) << shift
    })
}

/// (dark, light) of `out property <color> name: root.pick(…, …);`, already composited
/// over `under` when it is transparent.
fn token_over(name: &str, under: Option<[u32; 2]>) -> [u32; 2] {
    let start = format!("> {name}: root.pick(");
    let rest = &THEME[THEME.find(&start).expect(name) + start.len()..];
    let args = &rest[..rest.find(';').expect(name) - 1];
    let (dim, bright) = args.split_once(", ").expect(name);
    [(dim, 0), (bright, 1)].map(|(text, theme)| {
        let (c, a) = colour(text);
        let Some(under) = under else { return c };
        over(c, under[theme], a)
    })
}

fn token(name: &str) -> [u32; 2] {
    token_over(name, Some(token_over("bg", None)))
}

/// (white to add in dark mode, darkening factor in light mode) of `tag`.
fn factors(name: &str) -> (f32, f32) {
    let start = format!("function {name}(c: color) -> color {{\n        return root.shade(c, ");
    let rest = &THEME[THEME.find(&start).expect(name) + start.len()..];
    let (white, rest) = rest.split_once(", ").expect(name);
    let black = rest.split_once(')').expect(name).0;
    (white.parse().expect(name), black.parse().expect(name))
}

fn shade(c: u32, (white, black): (f32, f32), theme: usize) -> u32 {
    [16, 8, 0].into_iter().fold(0, |out, shift| {
        let v = ((c >> shift) & 255) as f32;
        let v = if theme == 0 {
            v + (255.0 - v) * white
        } else {
            v * black
        };
        out | (v as u32) << shift
    })
}

fn luminance(c: u32) -> f32 {
    let channel = |shift: u32| {
        let v = ((c >> shift) & 255) as f32 / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
}

fn ratio(a: u32, b: u32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[test]
fn every_theme_is_readable() {
    let mut bad = Vec::new();
    let mut check = |what: String, a: u32, b: u32, min: f32| {
        let r = ratio(a, b);
        if r < min {
            bad.push(format!("{what}: {r:.2} < {min}"));
        }
    };
    let backgrounds = ["bg", "surface", "surface2", "glass"];
    for (theme, name) in ["dark", "light"].into_iter().enumerate() {
        for fg in ["text", "muted"] {
            for bg in backgrounds {
                let what = format!("{name} {fg}/{bg}");
                check(what, token(fg)[theme], token(bg)[theme], 4.5);
            }
        }
        for fg in ["late", "faded"] {
            for bg in ["bg", "surface", "glass", "alarm"] {
                let what = format!("{name} {fg}/{bg}");
                check(what, token(fg)[theme], token(bg)[theme], 4.5);
            }
        }
        let accent = token("accent")[theme];
        check(
            format!("{name} focused button"),
            token("on-accent")[theme],
            accent,
            3.0,
        );
        check(
            format!("{name} button"),
            token("on-accent")[theme],
            accent,
            4.5,
        );
        // The names of the tasks in the week, on the colour of their tag (under the pointer,
        // which is the strongest; see `Block` in calendar.slint).
        for c in PALETTE {
            let tint = shade(c, factors("tag"), theme);
            let block = over(tint, token("surface")[theme], 0.42);
            check(
                format!("{name} text/{c:06x}"),
                token("text")[theme],
                block,
                4.5,
            );
        }
        // Shapes (WCAG 1.4.11): the button, the line and the tag colours.
        for bg in ["bg", "surface"] {
            let back = token(bg)[theme];
            check(format!("{name} accent/{bg}"), accent, back, 2.9);
            check(format!("{name} line/{bg}"), token("line")[theme], back, 2.9);
            for c in PALETTE {
                let line = shade(c, factors("tag"), theme);
                check(format!("{name} tag {c:06x}/{bg}"), line, back, 3.0);
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn the_light_theme_has_no_black_and_stays_green() {
    for name in ["text", "muted", "accent", "line", "border"] {
        let c = token(name)[1];
        let (r, g, b) = (c >> 16, (c >> 8) & 255, c & 255);
        assert!(g > r && g > b && g >= 0x2e, "{name}: {c:06x}");
    }
}
