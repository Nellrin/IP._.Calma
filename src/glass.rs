//! Wheels of glass, for Wrapped and for the widgets: every slice is a piece of a thick tube,
//! lit from the top left, with a bright rim and a soft shadow below.

use std::f32::consts::TAU;

/// Outer radius, as a fraction of the side: around it there is room for the shadow and for
/// the slice that stands out.
const RADIUS: f32 = 0.45;
/// How far that slice moves.
const POP: f32 = 0.018;
const SHADOW: [f32; 3] = [0.016, 0.063, 0.039];

/// Where each slice starts and ends, in radians from the top, clockwise.
fn slices(parts: &[f32]) -> Vec<(f32, f32)> {
    let total: f32 = parts.iter().sum();
    let mut from = 0.0;
    parts
        .iter()
        .map(|&part| {
            let to = from + part / total.max(f32::EPSILON) * TAU;
            (std::mem::replace(&mut from, to), to)
        })
        .collect()
}

/// A slice that is the whole wheel has no gap and does not stand out.
fn alone(parts: impl Iterator<Item = f32>) -> bool {
    parts.filter(|&p| p > 0.0).count() == 1
}

/// The middle of each slice, as a fraction of the side, for its label.
pub fn centres(parts: &[f32], hole: f32, pop: Option<usize>) -> Vec<(f32, f32)> {
    let pop = pop.filter(|_| !alone(parts.iter().copied()));
    let slices = slices(parts).into_iter().enumerate();
    slices
        .map(|(i, (a, b))| {
            let r = RADIUS * (hole + (1.0 - hole) * 0.56) + if pop == Some(i) { POP } else { 0.0 };
            let (sin, cos) = ((a + b) / 2.0).sin_cos();
            (0.5 + r * sin, 0.5 - r * cos)
        })
        .collect()
}

fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 1 up to `half` from the centre, with soft edges.
fn band(x: f32, half: f32, soft: f32) -> f32 {
    1.0 - smooth(half - soft, half + soft, x.abs())
}

fn mix(under: f32, over: f32, amount: f32) -> f32 {
    under + (over - under) * amount
}

/// Blurs one channel with three passes of a box, along the lines or along the columns.
fn blur(mask: &mut [f32], side: usize, reach: usize) {
    let mut line = vec![0.0; side];
    for (step, next) in [(1, side), (side, 1)] {
        for k in 0..side {
            for _ in 0..3 {
                let at = |i: usize| k * next + i * step;
                let mut sum = 0.0;
                for i in 0..side + reach {
                    if i < side {
                        sum += mask[at(i)];
                    }
                    if i > 2 * reach {
                        sum -= mask[at(i - 2 * reach - 1)];
                    }
                    if i >= reach {
                        line[i - reach] = sum / (2 * reach + 1) as f32;
                    }
                }
                line.iter().enumerate().for_each(|(i, &v)| mask[at(i)] = v);
            }
        }
    }
}

/// A square of `side` pixels, RGBA with the colour already multiplied by the opacity.
/// `hole` is a fraction of the radius and `pop` the slice that stands out.
pub fn wheel(side: usize, parts: &[(f32, [u8; 3])], hole: f32, pop: Option<usize>) -> Vec<u8> {
    let z = side as f32;
    let (outer, inner) = (RADIUS * z, RADIUS * z * hole);
    let wide = outer - inner;
    let (gap, corner, rim) = (0.012 * z, 0.018 * z, (0.0042 * z).max(1.0));
    let turns = slices(&parts.iter().map(|p| p.0).collect::<Vec<_>>());
    let alone = alone(parts.iter().map(|p| p.0));
    let pop = pop.filter(|&i| !alone && i < parts.len());

    // How deep inside slice `i` a point is; negative outside.
    let depth = |i: usize, x: f32, y: f32| {
        let (from, to) = turns[i];
        let r = x.hypot(y);
        let across = (outer - r).min(r - inner);
        if alone || across < -1.0 {
            return across;
        }
        let turn = x.atan2(-y).rem_euclid(TAU);
        let edge = |angle: f32| {
            if angle.abs() < 1.5 {
                r * angle.sin()
            } else {
                r * angle.signum()
            }
        };
        let size = (to - from) * inner;
        // A very thin slice gets less of a gap and less of a corner, so that it does not vanish.
        let trim = if size > gap * 1.8 {
            gap / 2.0
        } else {
            size * 0.2
        };
        let along = edge(turn - from).min(edge(to - turn)) - trim;
        let k = corner.min(size * 0.32).max(0.01);
        let (a, b) = (k - across, k - along);
        if a > 0.0 && b > 0.0 {
            k - a.hypot(b)
        } else {
            across.min(along)
        }
    };
    let moved = pop.map(|i| {
        let (sin, cos) = ((turns[i].0 + turns[i].1) / 2.0).sin_cos();
        (i, POP * z * sin, -POP * z * cos)
    });
    // The slice under a point, and the point as seen from it.
    let find = |x: f32, y: f32| {
        if let Some((i, dx, dy)) = moved {
            let d = depth(i, x - dx, y - dy);
            if d > -0.5 {
                return Some((i, d, x - dx, y - dy));
            }
        }
        let turn = x.atan2(-y).rem_euclid(TAU);
        let i = turns.iter().position(|t| turn >= t.0 && turn < t.1)?;
        let d = depth(i, x, y);
        (d > -0.5 && pop != Some(i)).then_some((i, d, x, y))
    };

    // The shadow is soft, so a quarter of the pixels is enough.
    let low = side.div_ceil(4);
    let mut shadow = vec![0.0; low * low];
    for (i, v) in shadow.iter_mut().enumerate() {
        let at = |k: usize| k as f32 * 4.0 + 2.0 - z / 2.0;
        *v = f32::from(find(at(i % low), at(i / low) - 0.022 * z).is_some());
    }
    blur(&mut shadow, low, (0.0035 * z).round().max(1.0) as usize);

    let mut out = vec![0; side * side * 4];
    for (i, pixel) in out.chunks_exact_mut(4).enumerate() {
        let (px, py) = ((i % side) as f32 + 0.5, (i / side) as f32 + 0.5);
        let (x, y) = (px - z / 2.0, py - z / 2.0);
        let dark = {
            let at = |v: f32| (v / 4.0 - 0.5).clamp(0.0, low as f32 - 1.0);
            let (sx, sy) = (at(px), at(py));
            let (cx, cy) = (sx as usize, sy as usize);
            let (rx, ry) = ((cx + 1).min(low - 1), (cy + 1).min(low - 1));
            let row = |cy: usize| mix(shadow[cy * low + cx], shadow[cy * low + rx], sx.fract());
            mix(row(cy), row(ry), sy.fract()) * 0.38
        };
        let (mut color, mut alpha) = (SHADOW, dark);
        if let Some((slice, d, x, y)) = find(x, y) {
            let r = x.hypot(y);
            let t = (r - inner) / wide;
            // Across the drawing, from the top left (0) to the bottom right (1).
            let light = ((x * 0.55 + y * 0.84) / outer + 1.0) / 2.0;
            // The light and the shade inside the tube are a little off its centre.
            let side = |dx: f32, dy: f32| (x * dx + y * dy) / r.max(1.0);
            let shade = band(t - 0.36 - side(0.03, 0.05), 0.15, 0.13) * 0.17;
            let glow = band(t - 0.62 + side(0.02, 0.03), 0.17, 0.13) * 0.42;
            let top = band(t - 0.85, 0.05, 0.05) * 0.85 * (1.0 - smooth(0.0, 0.62, light));
            let foot = band(t - 0.15, 0.04, 0.05) * 0.55 * smooth(0.45, 1.0, light);
            // The rim, bright at the top left and again, less, at the bottom right. What is too
            // thin for one keeps its colour.
            let (from, to) = turns[slice];
            let rim = rim.min((to - from) * inner * 0.12);
            let bright = if light < 0.45 {
                mix(0.95, 0.2, light / 0.45)
            } else {
                mix(0.12, 0.55, (light - 0.45) / 0.55)
            };
            let edge = (1.0 - smooth(rim * 0.7, rim * 1.5, d)) * bright;
            let body = parts[slice].1.map(|c| {
                let c = mix(mix(f32::from(c) / 255.0, 0.0, shade), 1.0, glow);
                mix(mix(mix(c, 1.0, top), 1.0, foot), 1.0, edge)
            });
            let cover = (d + 0.5).clamp(0.0, 1.0);
            let all = cover + alpha * (1.0 - cover);
            for (c, b) in color.iter_mut().zip(body) {
                *c = (b * cover + *c * alpha * (1.0 - cover)) / all.max(f32::EPSILON);
            }
            alpha = all;
        }
        for (byte, c) in pixel.iter_mut().zip(color) {
            *byte = (c * alpha * 255.0).round() as u8;
        }
        pixel[3] = (alpha * 255.0).round() as u8;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slices_have_their_place_and_their_colour() {
        let (red, blue) = ([200, 0, 0], [0, 0, 200]);
        let side = 200;
        let image = wheel(
            side,
            &[(1.0, red), (0.0, [0; 3]), (1.0, blue)],
            0.5,
            Some(0),
        );
        let at = |(x, y): (f32, f32)| {
            let i = (y * side as f32) as usize * side + (x * side as f32) as usize;
            &image[i * 4..i * 4 + 4]
        };
        let spots = centres(&[1.0, 0.0, 1.0], 0.5, Some(0));
        let (right, left) = (at(spots[0]), at(spots[2]));
        assert!(right[0] > right[2] && right[3] == 255, "{right:?}");
        assert!(left[2] > left[0] && left[3] == 255, "{left:?}");
        // The corner of the picture is empty, and nothing is brighter than its opacity.
        assert_eq!(at((0.0, 0.0)), [0; 4]);
        assert!(
            image
                .chunks_exact(4)
                .all(|p| p[..3].iter().all(|c| *c <= p[3]))
        );
        // Nothing to show, and a single slice, which has no gap at the top.
        assert!(wheel(40, &[], 0.5, None).iter().all(|b| *b == 0));
        let whole = wheel(100, &[(3.0, red)], 0.5, None);
        assert_eq!(whole[(10 * 100 + 50) * 4 + 3], 255);
    }
}
