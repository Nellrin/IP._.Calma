//! Clock geometry: the inner dial is the morning (00h to 11h59), the outer ring the
//! afternoon and evening (12h to 23h59). Everything fits a 1000×1000 square, with
//! zero at the top, running clockwise.

use std::f32::consts::TAU;
use std::fmt::Write;

/// Radii (inner, outer) of the painted bands. They must match `pickers.slint`.
const AM: (f32, f32) = (200.0, 325.0);
const PM: (f32, f32) = (345.0, 495.0);
/// From here outwards, a tap counts as afternoon or evening.
const SPLIT: f32 = 335.0;
const HALF: u32 = 12 * 60;
const STEP: u32 = 5;

/// Angle (fraction of a turn) and radius of a point on a dial of side `size`.
fn polar(x: f32, y: f32, size: f32) -> (f32, f32) {
    let k = 1000.0 / size.max(1.0);
    let (dx, dy) = (x * k - 500.0, y * k - 500.0);
    (dx.atan2(-dy).rem_euclid(TAU) / TAU, dx.hypot(dy))
}

/// The time (in minutes, in steps of 5) at the tapped point.
pub fn minute_at(x: f32, y: f32, size: f32) -> u32 {
    let (turn, radius) = polar(x, y, size);
    let half = (turn * (HALF / STEP) as f32).round() as u32 * STEP % HALF;
    if radius > SPLIT { half + HALF } else { half }
}

/// Where the hand for a time sits, in the same coordinates as the tap.
pub fn handle_pos(minute: u32, size: f32) -> (f32, f32) {
    let radius = if minute % 1440 < HALF {
        (AM.0 + AM.1) / 2.0
    } else {
        (PM.0 + PM.1) / 2.0
    };
    let angle = (minute % HALF) as f32 / HALF as f32 * TAU;
    let k = size / 1000.0;
    (
        (500.0 + radius * angle.sin()) * k,
        (500.0 - radius * angle.cos()) * k,
    )
}

fn point(radius: f32, degrees: f32) -> (f32, f32) {
    let a = degrees.to_radians();
    (500.0 + radius * a.sin(), 500.0 - radius * a.cos())
}

/// Ring segment between two angles (at most 180°).
fn slice(out: &mut String, (r0, r1): (f32, f32), a0: f32, a1: f32) {
    let ((x0, y0), (x1, y1)) = (point(r1, a0), point(r1, a1));
    let ((x2, y2), (x3, y3)) = (point(r0, a1), point(r0, a0));
    let _ = write!(
        out,
        "M {x0:.1} {y0:.1} A {r1} {r1} 0 0 1 {x1:.1} {y1:.1} \
         L {x2:.1} {y2:.1} A {r0} {r0} 0 0 0 {x3:.1} {y3:.1} Z "
    );
}

/// SVG path of what the interval paints on one of the dials. If the end is not
/// after the start, the interval crosses midnight.
pub fn sector(from: u32, to: u32, pm: bool) -> String {
    let pieces: [(u32, u32); 2] = if to > from {
        [(from, to), (0, 0)]
    } else if to < from {
        [(from, 2 * HALF), (0, to)]
    } else {
        [(0, 0), (0, 0)]
    };
    let (lo, radii) = if pm { (HALF, PM) } else { (0, AM) };
    let mut out = String::new();
    for (a, b) in pieces {
        let (a, b) = (a.clamp(lo, lo + HALF), b.clamp(lo, lo + HALF));
        if b <= a {
            continue;
        }
        let deg = |m: u32| (m - lo) as f32 * 0.5;
        // In two halves, so that a full turn can also be drawn.
        let mid = (deg(a) + deg(b)) / 2.0;
        slice(&mut out, radii, deg(a), mid);
        slice(&mut out, radii, mid, deg(b));
    }
    out
}

/// Slice between two fractions of a turn (0 = top), in the same 1000×1000 square.
/// With `inner` 0 it is a pie slice; otherwise, a ring segment.
fn arc(out: &mut String, (inner, outer): (f32, f32), from: f32, to: f32) {
    // A full turn does not fit a single arc, so it is drawn in two halves.
    if to - from > 0.99 {
        // A full pie is a circle without radii, so that the outline does not split it.
        if inner == 0.0 {
            let (top, bottom) = (500.0 - outer, 500.0 + outer);
            let _ = write!(
                out,
                "M 500 {top} A {outer} {outer} 0 1 1 500 {bottom} \
                 A {outer} {outer} 0 1 1 500 {top} Z "
            );
            return;
        }
        let mid = (from + to) / 2.0;
        arc(out, (inner, outer), from, mid);
        arc(out, (inner, outer), mid, to);
        return;
    }
    let large = u8::from(to - from > 0.5);
    let (a0, a1) = (from * 360.0, to * 360.0);
    let ((x0, y0), (x1, y1)) = (point(outer, a0), point(outer, a1));
    let _ = if inner > 0.0 {
        let ((x2, y2), (x3, y3)) = (point(inner, a1), point(inner, a0));
        write!(
            out,
            "M {x0:.1} {y0:.1} A {outer} {outer} 0 {large} 1 {x1:.1} {y1:.1} \
             L {x2:.1} {y2:.1} A {inner} {inner} 0 {large} 0 {x3:.1} {y3:.1} Z "
        )
    } else {
        write!(
            out,
            "M 500 500 L {x0:.1} {y0:.1} A {outer} {outer} 0 {large} 1 {x1:.1} {y1:.1} Z "
        )
    };
}

/// A ring (or pie) with one slice per count and a gap between neighbours.
/// For each one: the drawing and where to put the label, as a fraction of the side.
pub fn chart(counts: &[usize], radii: (f32, f32)) -> Vec<(String, f32, f32)> {
    let total: usize = counts.iter().sum();
    let gap = if counts.iter().filter(|&&c| c > 0).count() > 1 {
        1.3 / 360.0
    } else {
        0.0
    };
    let mut start = 0.0;
    counts
        .iter()
        .map(|&c| {
            let part = c as f32 / total.max(1) as f32;
            let mut path = String::new();
            if c > 0 {
                // A very thin slice gets no gap, so that it does not vanish.
                let trim = if part > 2.0 * gap { gap / 2.0 } else { 0.0 };
                arc(&mut path, radii, start + trim, start + part - trim);
            }
            let (x, y) = point((radii.0 + radii.1) * 0.6, (start + part / 2.0) * 360.0);
            start += part;
            (path, x / 1000.0, y / 1000.0)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touching_the_two_dials() {
        // 7h on the inner dial and 19h on the outer one: same angle, different radius.
        for minute in [0, 7 * 60, 11 * 60 + 55, 12 * 60, 19 * 60, 23 * 60 + 30] {
            let (x, y) = handle_pos(minute, 300.0);
            assert_eq!(minute_at(x, y, 300.0), minute, "{minute}");
        }
        assert_eq!(minute_at(150.0, 100.0, 300.0), 0); // top, inner
        assert_eq!(minute_at(150.0, 5.0, 300.0), 12 * 60); // top, outer
    }

    #[test]
    fn painting_seven_to_nineteen() {
        // Morning: from 7h (210°) to the top. Afternoon: from the top to 19h (210°).
        let am = sector(7 * 60, 19 * 60, false);
        let (x, y) = point(AM.1, 210.0);
        assert!(am.starts_with(&format!("M {x:.1} {y:.1}")), "{am}");
        assert!(am.contains("500.0 175.0"), "{am}"); // top of the inner dial
        let pm = sector(7 * 60, 19 * 60, true);
        assert!(pm.starts_with("M 500.0 5.0"), "{pm}");
        let (x, y) = point(PM.1, 210.0);
        assert!(pm.contains(&format!("{x:.1} {y:.1}")), "{pm}");
    }

    #[test]
    fn chart_slices() {
        let c = chart(&[1, 0, 1], (0.0, 480.0));
        assert!(c[0].0.starts_with("M 500 500 L"), "{}", c[0].0);
        assert_eq!(c[1].0, "");
        // Upper half on the right and half on the left.
        assert!(c[0].1 > 0.5 && c[2].1 < 0.5);
        // A single slice is the full turn, in two halves.
        assert_eq!(chart(&[5], (330.0, 480.0))[0].0.matches('M').count(), 2);
        assert!(!chart(&[5], (0.0, 480.0))[0].0.contains('L'));
    }

    #[test]
    fn nothing_and_wrapping() {
        assert_eq!(sector(9 * 60, 10 * 60, true), "");
        assert_eq!(sector(9 * 60, 9 * 60, false), "");
        // 22h → 02h paints both dials.
        assert!(!sector(22 * 60, 2 * 60, false).is_empty());
        assert!(!sector(22 * 60, 2 * 60, true).is_empty());
    }
}
