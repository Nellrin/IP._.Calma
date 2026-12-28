//! What the home screen widgets show, for Android and iOS. The drawings are made here, so
//! that both phones match; Kotlin and Swift only put them on the screen.

use crate::model::{Repeat, Store, Task, fmt_hm, now};
use crate::{filter, glass, stats, storage, view, wrapped};
use chrono::{Datelike, NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::PathBuf;
use tiny_skia::*;
use ttf_parser::{Face, OutlineBuilder};

const ROUND: &[u8] = include_bytes!("../assets/Fredoka-Bold.ttf");
const SANS: &[u8] = include_bytes!("../assets/Inter-SemiBold.otf");
/// Rows in the list widget. shortcut: the rest is only in the app, raise it if a list is longer.
const ROWS: usize = 50;

#[derive(Deserialize)]
pub struct Request {
    /// The app's own folder.
    dir: PathBuf,
    what: What,
    /// Size of the drawing, in the density-independent units of the phone.
    #[serde(default)]
    w: f32,
    #[serde(default)]
    h: f32,
    /// Pixels per unit.
    #[serde(default)]
    scale: f32,
    /// The drawing in words, for screen readers.
    #[serde(default)]
    words: bool,
    #[serde(default)]
    id: u64,
}

#[derive(Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
enum What {
    Ring,
    Week,
    Month,
    Count,
    Fact,
    List,
    Tick,
}

/// Colours of the theme in `ui/theme.slint`, as 0xAARRGGBB.
#[derive(Serialize, Clone, Copy)]
struct Look {
    light: bool,
    bg: u32,
    /// What is on the glass: a task, a day.
    node: u32,
    text: u32,
    muted: u32,
    late: u32,
    accent: u32,
    #[serde(skip)]
    on_accent: u32,
}

const DARK: Look = Look {
    light: false,
    bg: 0xFF0F2319,
    node: 0xFF1E3127,
    text: 0xFFEEF6EE,
    muted: 0xFFB7CBB8,
    late: 0xFFFF9C92,
    accent: 0xFF8FC696,
    on_accent: 0xFF122017,
};
const LIGHT: Look = Look {
    light: true,
    bg: 0xFFE1EEE4,
    node: 0xFFF3F9F5,
    text: 0xFF1C2E22,
    muted: 0xFF40594A,
    late: 0xFFA3170F,
    accent: 0xFF1F5A3A,
    on_accent: 0xFFFAFDFB,
};

/// The slices of the wheel (dark, light).
const GREENS: [[u32; 8]; 2] = [
    [
        0x8FC696, 0xC9F0D2, 0x3F9D63, 0x6B9C86, 0xA9D8C4, 0x5FD08A, 0x2F7D6B, 0xB7D58A,
    ],
    [
        0x3B8F61, 0x1F6243, 0x6CC287, 0x7FAE98, 0xA9D3BD, 0x2F7F7A, 0x8BB04A, 0x4F6F3F,
    ],
];

/// `top` over `low`, with that opacity.
fn blend(top: u32, low: u32, amount: f32) -> u32 {
    [16, 8, 0].into_iter().fold(0xFF00_0000, |out, shift| {
        let (a, b) = ((top >> shift & 0xFF) as f32, (low >> shift & 0xFF) as f32);
        out | ((a * amount + b * (1.0 - amount)).round() as u32) << shift
    })
}

fn fade(color: u32, alpha: f32) -> u32 {
    color & 0xFF_FFFF | ((alpha * 255.0).round() as u32) << 24
}

impl Look {
    /// The green of a tag in the wheel, by its place in the alphabet, so that it stays the same.
    fn green(&self, store: &Store, tag: &str) -> [u8; 3] {
        let place = filter::tags(store).iter().position(|t| t == tag);
        let [_, r, g, b] = GREENS[usize::from(self.light)][place.unwrap_or(0) % 8].to_be_bytes();
        [r, g, b]
    }

    /// The glass of a widget, as in `drawable/card_dark.xml` and `card_light.xml`.
    fn card(&self) -> u32 {
        if self.light { 0xDBE2F0E5 } else { 0xD614261C }
    }

    /// A tag colour, as `Theme.tag` shows it.
    fn tag(&self, c: u32) -> u32 {
        let channel = |shift: u32| {
            let v = (c >> shift & 0xFF) as f32;
            let v = if self.light {
                v * 0.62
            } else {
                v + (255.0 - v) * 0.15
            };
            (v.round() as u32) << shift
        };
        0xFF00_0000 | channel(16) | channel(8) | channel(0)
    }
}

#[derive(Serialize)]
struct Row {
    id: u64,
    title: String,
    when: String,
    color: u32,
    done: bool,
    late: bool,
}

#[derive(Serialize)]
struct List {
    look: Look,
    rows: Vec<Row>,
}

#[derive(Serialize)]
struct Fact {
    look: Look,
    label: String,
    value: String,
    detail: String,
}

/// One call for everything: a request in JSON, and back comes a PNG, JSON or text.
/// Empty if the request makes no sense or the tasks could not be saved.
pub fn call(request: &[u8]) -> Vec<u8> {
    serde_json::from_slice(request)
        .ok()
        .and_then(|r| answer(&r, now()))
        .unwrap_or_default()
}

fn answer(r: &Request, now: NaiveDateTime) -> Option<Vec<u8>> {
    let found = storage::peek(r.dir.clone());
    if r.what == What::Tick {
        let (storage, mut store) = found?;
        let task = store.task_mut(r.id)?;
        let value = !task.is_done(&[], now.date());
        task.set_done(&[], value, now.date());
        storage.save(&store).ok()?;
        return Some(b"ok".to_vec());
    }
    // Before the app is opened for the first time there is no file.
    let store = found.map(|(_, store)| store).unwrap_or_default();
    let look = if store.light { LIGHT } else { DARK };
    match r.what {
        What::List => serde_json::to_vec(&List {
            look,
            rows: rows(&store, now),
        })
        .ok(),
        What::Fact => serde_json::to_vec(&fact(&store, now, look)).ok(),
        _ if r.words => Some(words(r.what, &store, now).into_bytes()),
        _ => {
            let mut c = Canvas::new(r.w, r.h, r.scale)?;
            match r.what {
                What::Ring => ring(&mut c, &store, now, look),
                What::Week => week(&mut c, &store, now, look),
                What::Month => month(&mut c, &store, now, look),
                _ => number(&mut c, due_on(&store, now.date(), now.date()).len()),
            }
            c.map.encode_png().ok()
        }
    }
}

// ---------------------------------------------------------------- figures

/// Still to be done, at any time.
fn open(store: &Store, today: NaiveDate) -> impl Iterator<Item = &Task> {
    store
        .tasks
        .iter()
        .filter(move |t| t.cancelled.is_none() && !t.series_over(today) && !t.own_done(&[], today))
}

/// Still to be done on that day. A repetition of an earlier day can no longer be done.
fn due_on(store: &Store, day: NaiveDate, today: NaiveDate) -> Vec<&Task> {
    let pending = |t: &&Task| {
        if t.repeats() {
            day > today || (day == today && !t.own_done(&[], today))
        } else {
            t.done.is_none()
        }
    };
    let tasks = store.tasks.iter();
    tasks.filter(|t| t.occurs_on(day)).filter(pending).collect()
}

/// (tag, tasks still to be done), from the largest to the smallest.
fn by_tag(store: &Store, today: NaiveDate) -> Vec<(&str, usize)> {
    let mut tags: Vec<(&str, usize)> = Vec::new();
    for t in open(store, today) {
        let tag = t.primary_tag();
        match tags.iter_mut().find(|(name, _)| *name == tag) {
            Some((_, n)) => *n += 1,
            None => tags.push((tag, 1)),
        }
    }
    tags.sort_by_key(|&(name, n)| (std::cmp::Reverse(n), name));
    tags
}

/// The tasks by deadline. What was completed today keeps its place, so that it can be undone.
fn rows(store: &Store, now: NaiveDateTime) -> Vec<Row> {
    let today = now.date();
    let mut list: Vec<(Option<NaiveDateTime>, Task, &Task)> = store
        .tasks
        .iter()
        .filter(|t| t.cancelled.is_none() && !t.series_over(today))
        .filter(|t| t.done.is_none_or(|d| d == today) || !t.own_done(&[], today))
        .map(|t| {
            // Once today's repetition is done, `deadline` moves on to the next one.
            let undone = Task {
                done: None,
                ..t.clone()
            };
            (undone.deadline(now), undone, t)
        })
        .collect();
    list.sort_by_key(|(deadline, _, t)| (deadline.is_none(), *deadline, t.id));
    let look = if store.light { LIGHT } else { DARK };
    list.into_iter()
        .take(ROWS)
        .map(|(deadline, undone, t)| {
            let done = t.own_done(&[], today);
            let late = !done && deadline.is_some_and(|d| d < now);
            Row {
                id: t.id,
                title: t.name.clone(),
                when: view::when(&undone, now, None).unwrap_or_else(|| "No deadline".into()),
                color: if late {
                    look.late
                } else {
                    look.tag(store.color_of(t.primary_tag()))
                },
                done,
                late,
            }
        })
        .collect()
}

/// One of the year's figures from "Wrapped", leaving out the discouraging ones.
fn fact(store: &Store, now: NaiveDateTime, look: Look) -> Fact {
    const BAD: [&str; 2] = ["Longest delay", "Waiting the longest"];
    let year = stats::year(store, now.year(), now, &BTreeSet::new());
    let good: Vec<_> = wrapped::facts(&year)
        .into_iter()
        .filter(|f| !BAD.contains(&f.label.as_str()))
        .filter(|f| f.label != "On time" || year.on_time >= year.done_late)
        .collect();
    // A new one every half hour, in an order with no visible pattern.
    let turn = (now.and_utc().timestamp() / 1800) as u64;
    let pick = turn.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 32;
    let Some(f) = good.get(pick as usize % good.len().max(1)) else {
        return Fact {
            look,
            label: "Wrapped".into(),
            value: "Soon".into(),
            detail: "complete a task to begin".into(),
        };
    };
    Fact {
        look,
        label: f.label.to_string(),
        value: f.value.to_string(),
        detail: f.detail.to_string(),
    }
}

fn tasks(n: usize) -> String {
    format!("{n} {} to do", if n == 1 { "task" } else { "tasks" })
}

fn words(what: What, store: &Store, now: NaiveDateTime) -> String {
    let today = now.date();
    let days = |first: NaiveDate, n: u64| {
        (0..n)
            .map(|i| first + chrono::Days::new(i))
            .map(|d| (d, due_on(store, d, today).len()))
            .filter(|&(_, n)| n > 0)
            .map(|(d, n)| format!(", {}: {n}", view::day_name(d, today)))
            .collect::<String>()
    };
    match what {
        What::Ring => {
            let tags = by_tag(store, today);
            let list: String = tags.iter().map(|(t, n)| format!(", {t}: {n}")).collect();
            tasks(tags.iter().map(|t| t.1).sum()) + &list
        }
        What::Week => format!("Next 7 days{}", days(today, 7)),
        What::Month => {
            let first = view::first_of_month(today);
            let title = view::month_title(today);
            title + &days(first, u64::from(month_days(first)))
        }
        _ => tasks(due_on(store, today, today).len()) + " today",
    }
}

fn month_days(first: NaiveDate) -> u32 {
    (first + chrono::Months::new(1) - first).num_days() as u32
}

// ---------------------------------------------------------------- drawings

struct Canvas {
    map: Pixmap,
    w: f32,
    h: f32,
    scale: Transform,
}

fn paint(argb: u32) -> Paint<'static> {
    let [a, r, g, b] = argb.to_be_bytes();
    let mut paint = Paint::default();
    paint.set_color_rgba8(r, g, b, a);
    paint
}

impl Canvas {
    fn new(w: f32, h: f32, scale: f32) -> Option<Canvas> {
        // The sizes come from the launcher; an absurd one must not take all the memory.
        let px = |v: f32| (v * scale).clamp(1.0, 2000.0) as u32;
        Some(Canvas {
            map: Pixmap::new(px(w), px(h))?,
            w,
            h,
            scale: Transform::from_scale(scale, scale),
        })
    }

    fn fill(&mut self, path: Option<Path>, paint: &Paint) {
        if let Some(path) = path {
            let map = &mut self.map;
            map.fill_path(&path, paint, FillRule::Winding, self.scale, None);
        }
    }

    fn stroke(&mut self, path: Option<Path>, paint: &Paint, width: f32) {
        if let Some(path) = path {
            let stroke = Stroke {
                width,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            self.map
                .stroke_path(&path, paint, &stroke, self.scale, None);
        }
    }

    /// Text at the height of `y`, by the middle of its capitals. `align`: where `x` is in the
    /// text, from 0 (its start) to 1 (its end).
    fn text(&mut self, text: &str, (x, y): (f32, f32), align: f32, size: f32, color: u32) {
        self.fill(
            letters(SANS, text, (x, y), align, size, TIGHT),
            &paint(color),
        );
    }

    /// The glass behind everything. No launcher blurs what is behind a widget, so it is only
    /// tinted, and lets a little of the wallpaper through.
    fn card(&mut self, look: Look) {
        // The iPhone has its own background, with its own corners (see Widgets.swift).
        if cfg!(target_os = "ios") {
            return;
        }
        let (w, h) = (self.w, self.h);
        let color = look.card();
        self.fill(rounded(0.0, 0.0, w, h, CORNER), &paint(color));
        let sheen = fade(0xFFFFFF, if look.light { 0.6 } else { 0.07 });
        let sheen = shade((0.0, 0.0, sheen), (0.0, h * 0.38, fade(sheen, 0.0)));
        self.fill(rounded(0.0, 0.0, w, h, CORNER), &sheen);
        self.edge((0.0, 0.0, w, h), CORNER, look);
    }

    /// The edge of a piece of glass: bright at the top left, and it fades around.
    fn edge(&mut self, (x, y, w, h): Area, r: f32, look: Look) {
        let (lit, dim) = if look.light {
            (0xFFFDFEFD, fade(look.accent, 0.14))
        } else {
            (fade(look.text, 0.4), fade(look.text, 0.13))
        };
        let light = shade((x, y, lit), (x + w * 0.15, y + h * 0.45, dim));
        let path = rounded(x + 0.5, y + 0.5, w - 1.0, h - 1.0, r - 0.5);
        self.stroke(path, &light, 1.0);
    }

    /// A task: glass in the colour of its tag.
    fn piece(&mut self, (x, y, w, h): Area, r: f32, tint: u32, alpha: f32, look: Look) {
        let r = r.min(w / 2.0).min(h / 2.0);
        let body = blend(tint, look.node, 0.42);
        let top = blend(
            blend(tint, 0xFFFFFF, 0.6),
            body,
            if look.light { 0.45 } else { 1.0 },
        );
        let edge = shade(
            (x, y, fade(top, alpha)),
            (x, y + 3.0, fade(blend(tint, body, 0.4), alpha)),
        );
        self.fill(rounded(x, y, w, h, r), &edge);
        let sheen = shade(
            (x, y, fade(blend(0xFFFFFF, body, 0.16), alpha)),
            (x, y + h * 0.6, fade(body, alpha)),
        );
        let inner = rounded(x + 0.8, y + 0.8, w - 1.6, h - 1.6, (r - 0.8).max(0.0));
        self.fill(inner, &sheen);
    }
}

/// (left, top, width, height)
type Area = (f32, f32, f32, f32);

const CORNER: f32 = 24.0;

/// From one colour at a point to another at a second point.
fn shade(from: (f32, f32, u32), to: (f32, f32, u32)) -> Paint<'static> {
    let color = |argb: u32| {
        let [a, r, g, b] = argb.to_be_bytes();
        Color::from_rgba8(r, g, b, a)
    };
    let stops = vec![
        GradientStop::new(0.0, color(from.2)),
        GradientStop::new(1.0, color(to.2)),
    ];
    let points = (Point::from_xy(from.0, from.1), Point::from_xy(to.0, to.1));
    Paint {
        shader: LinearGradient::new(
            points.0,
            points.1,
            stops,
            SpreadMode::Pad,
            Transform::identity(),
        )
        .unwrap_or(Shader::SolidColor(color(to.2))),
        anti_alias: true,
        ..Paint::default()
    }
}

fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    // How far the handles of a Bézier curve sit from the corner of a circle.
    let k = r * 0.4477;
    let (x2, y2) = (x + w, y + h);
    let mut p = PathBuilder::new();
    p.move_to(x + r, y);
    p.line_to(x2 - r, y);
    p.cubic_to(x2 - k, y, x2, y + k, x2, y + r);
    p.line_to(x2, y2 - r);
    p.cubic_to(x2, y2 - k, x2 - k, y2, x2 - r, y2);
    p.line_to(x + r, y2);
    p.cubic_to(x + k, y2, x, y2 - k, x, y2 - r);
    p.line_to(x, y + r);
    p.cubic_to(x, y + k, x + k, y, x + r, y);
    p.close();
    p.finish()
}

struct Pen {
    path: PathBuilder,
    x: f32,
    y: f32,
    k: f32,
}

impl OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        let Pen { x: a, y: b, k, .. } = *self;
        self.path.move_to(a + x * k, b - y * k);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let Pen { x: a, y: b, k, .. } = *self;
        self.path.line_to(a + x * k, b - y * k);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let Pen { x: a, y: b, k, .. } = *self;
        self.path
            .quad_to(a + x1 * k, b - y1 * k, a + x * k, b - y * k);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let Pen { x: a, y: b, k, .. } = *self;
        let (x1, y1, x2, y2) = (a + x1 * k, b - y1 * k, a + x2 * k, b - y2 * k);
        self.path.cubic_to(x1, y1, x2, y2, a + x * k, b - y * k);
    }
    fn close(&mut self) {
        self.path.close();
    }
}

/// Space added after each letter, for a size of 1: less than none, for the small text here.
const TIGHT: f32 = -0.025;

/// The outline of the text, with its middle height at `y`.
fn letters(
    font: &[u8],
    text: &str,
    (x, y): (f32, f32),
    align: f32,
    size: f32,
    space: f32,
) -> Option<Path> {
    let face = Face::parse(font, 0).ok()?;
    let k = size / f32::from(face.units_per_em());
    let capital = f32::from(face.capital_height().unwrap_or(700)) * k;
    let mut pen = Pen {
        path: PathBuilder::new(),
        x: x - (width(&face, text, space) - space) * size * align,
        y: y + capital / 2.0,
        k,
    };
    for glyph in text.chars().filter_map(|c| face.glyph_index(c)) {
        face.outline_glyph(glyph, &mut pen);
        pen.x += f32::from(face.glyph_hor_advance(glyph).unwrap_or(0)) * k + space * size;
    }
    pen.path.finish()
}

/// Width of the text, for a size of 1.
fn width(face: &Face, text: &str, space: f32) -> f32 {
    let glyphs = text.chars().filter_map(|c| face.glyph_index(c));
    let advance = |g| f32::from(face.glyph_hor_advance(g).unwrap_or(0));
    glyphs
        .map(|g| advance(g) / f32::from(face.units_per_em()) + space)
        .sum()
}

/// The text in at most `lines` lines of that width (for a size of 1), with "…" if it does not
/// fit. Nothing if the font lacks one of its characters: better the hour alone than gaps.
fn wrap(text: &str, room: f32, lines: usize) -> Vec<String> {
    let Ok(face) = Face::parse(SANS, 0) else {
        return Vec::new();
    };
    if text.chars().any(|c| face.glyph_index(c).is_none()) {
        return Vec::new();
    }
    let mut out: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match out.last_mut() {
            Some(line) if out_of_room(&face, line, word, room) => out.push(word.into()),
            Some(line) => *line += &format!(" {word}"),
            None => out.push(word.into()),
        }
    }
    let cut = out.len() > lines;
    out.truncate(lines);
    let last = out.len().saturating_sub(1);
    for (i, line) in out.iter_mut().enumerate() {
        if width(&face, line, TIGHT) > room || cut && i == last {
            while !line.is_empty() && width(&face, &format!("{line}…"), TIGHT) > room {
                line.pop();
            }
            line.truncate(line.trim_end().len());
            line.push('…');
        }
    }
    out
}

fn out_of_room(face: &Face, line: &str, word: &str, room: f32) -> bool {
    width(face, &format!("{line} {word}"), TIGHT) > room
}

/// 2×2: only the wheel, with one slice per tag.
fn ring(c: &mut Canvas, store: &Store, now: NaiveDateTime, look: Look) {
    let size = c.w.min(c.h);
    let (x, y) = ((c.w - size) / 2.0, (c.h - size) / 2.0);
    let r = size / 2.0;
    c.fill(rounded(x, y, size, size, r), &paint(look.card()));
    c.edge((x, y, size, size), r, look);
    let parts: Vec<(f32, [u8; 3])> = by_tag(store, now.date())
        .into_iter()
        .map(|(tag, n)| (n as f32, look.green(store, tag)))
        .collect();
    const HOLE: f32 = 0.455;
    let hole = size * 0.45 * HOLE;
    if parts.is_empty() {
        let track = PathBuilder::from_circle(x + r, y + r, (size * 0.45 + hole) / 2.0);
        c.stroke(track, &paint(look.node), size * 0.45 - hole);
        return;
    }
    let side = (size * c.scale.sx) as usize;
    let pixels = glass::wheel(side, &parts, HOLE, None);
    if let Some(wheel) = PixmapRef::from_bytes(&pixels, side as u32, side as u32) {
        let (left, top) = ((x * c.scale.sx) as i32, (y * c.scale.sy) as i32);
        let (plain, still) = (PixmapPaint::default(), Transform::identity());
        c.map.draw_pixmap(left, top, wheel, &plain, still, None);
    }
    // A lens in the middle.
    let lens = hole - size * 0.022;
    let area = (x + r - lens, y + r - lens, 2.0 * lens, 2.0 * lens);
    c.fill(
        rounded(area.0, area.1, area.2, area.3, lens),
        &paint(fade(look.node, 0.6)),
    );
    c.edge(area, lens, look);
}

fn initial(day: NaiveDate) -> &'static str {
    ["M", "T", "W", "T", "F", "S", "S"][day.weekday().num_days_from_monday() as usize]
}

/// A task as the calendars show it.
struct Mark {
    tint: u32,
    name: String,
    /// "09h00", or nothing when it can be done at any time.
    hour: String,
    done: bool,
}

/// What is to be done on a day or, on the days gone by, also what was done.
fn marks(store: &Store, day: NaiveDate, now: NaiveDateTime, look: Look) -> Vec<Mark> {
    let today = now.date();
    let pending = due_on(store, day, today);
    let done = store
        .tasks
        .iter()
        .filter(|t| day < today && (t.done == Some(day) || t.history.contains(&day)))
        .filter(|t| !pending.iter().any(|p| p.id == t.id));
    let mark = |t: &Task, done: bool| {
        let late = !done && !t.repeats() && t.deadline(now).is_some_and(|d| d < now);
        // A task that began earlier has no hour of its own today.
        let begins = t.repeats() || t.start.is_none_or(|s| s.date() == day);
        let hour = t.segment(day).filter(|_| begins).map(|(from, to)| {
            let due = t.repeat == Repeat::Never && t.start.is_none();
            if due { to } else { from }
        });
        let color = look.tag(store.color_of(t.primary_tag()));
        let mark = Mark {
            tint: if late { look.late } else { color },
            name: t.name.clone(),
            hour: hour.map(fmt_hm).unwrap_or_default(),
            done,
        };
        (hour.is_none(), hour, mark)
    };
    let mut all: Vec<_> = pending
        .iter()
        .map(|t| mark(t, false))
        .chain(done.map(|t| mark(t, true)))
        .collect();
    all.sort_by_key(|m| (m.0, m.1));
    all.into_iter().map(|m| m.2).collect()
}

/// 1×4: today and the next six days, a piece of glass for each task. Small, only its colour
/// and its hour; taller, its name too.
fn week(c: &mut Canvas, store: &Store, now: NaiveDateTime, look: Look) {
    let s = (c.w / 554.0).min(c.h / 125.0).clamp(0.55, 1.1);
    let (pad, between, gap, font) = (11.0 * s, 7.0 * s, 5.0 * s, 15.0 * s);
    let named = c.h >= 180.0;
    c.card(look);
    // Today is almost twice as wide as the others.
    const TODAY: f32 = 1.95;
    let one = (c.w - 2.0 * pad - 6.0 * between) / (6.0 + TODAY);
    let top = pad + 28.0 * s;
    let tall = c.h - top - pad;
    let mut x = pad;
    for i in 0..7 {
        let day = now.date() + chrono::Days::new(i);
        let w = if i == 0 { one * TODAY } else { one };
        let y = pad + 11.0 * s;
        let number = day.day().to_string();
        let edge = x + w - 4.0 * s;
        if i == 0 {
            c.text("Today", (x + 4.0 * s, y), 0.0, font, look.text);
            let pill = (x + w - 28.0 * s, y - 11.0 * s, 28.0 * s, 22.0 * s);
            c.fill(
                rounded(pill.0, pill.1, pill.2, pill.3, 11.0 * s),
                &paint(look.accent),
            );
            c.text(
                &number,
                (pill.0 + pill.2 / 2.0, y),
                0.5,
                font,
                look.on_accent,
            );
        } else {
            c.text(initial(day), (x + 4.0 * s, y), 0.0, font, look.muted);
            c.text(&number, (edge, y), 1.0, font, look.text);
        }

        let marks = marks(store, day, now, look);
        // Small, today has two columns.
        let columns = if i == 0 && !named && marks.len() > 1 {
            2
        } else {
            1
        };
        let least = if named { 34.0 } else { 19.0 } * s;
        let lines = (((tall + gap) / (least + gap)) as usize).max(1);
        let room = lines * columns;
        let shown = marks.len().min(room);
        let rows = shown.div_ceil(columns).max(1);
        // Beside the others, what has an hour takes more height when there are names to read.
        let weight = |m: &Mark| {
            if named && i > 0 && !m.hour.is_empty() {
                1.7
            } else {
                1.0
            }
        };
        let total: f32 = marks[..shown].iter().step_by(columns).map(weight).sum();
        let unit = (tall - (rows - 1) as f32 * gap) / total.max(1.0);
        let mut y = top;
        for (k, m) in marks[..shown].iter().enumerate() {
            let h = unit * weight(m);
            // The last one, without a neighbour, takes both columns.
            let alone = columns == 1 || k + 1 == shown && k % 2 == 0;
            let wide = if alone { w } else { (w - gap) / 2.0 };
            let left = x + (k % columns) as f32 * (wide + gap);
            c.piece((left, y, wide, h), 11.0 * s, m.tint, 1.0, look);
            let middle = (left + wide / 2.0, y + h / 2.0);
            if k + 1 == room && marks.len() > room {
                let rest = format!("+{}", marks.len() - room + 1);
                c.text(&rest, middle, 0.5, font, look.text);
            } else if !named || h < 30.0 * s {
                // An hour is almost three times as wide as its letters are high.
                let font = font.min((wide - 6.0 * s) / 2.9);
                c.text(&m.hour, middle, 0.5, font, look.text);
            } else {
                let font = if i == 0 { font } else { font * 0.92 };
                name(c, m, (left, y, wide, h), font, look);
            }
            if k % columns == columns - 1 || alone {
                y += h + gap;
            }
        }
        x += w + between;
    }
}

/// The name of a task at the top of its piece of glass, and its hour at the bottom.
fn name(c: &mut Canvas, m: &Mark, (x, y, w, h): Area, font: f32, look: Look) {
    let (side, line) = (font * 0.4, font * 1.15);
    let hour = if m.hour.is_empty() { 0.0 } else { line };
    let lines = ((h - 2.0 * side - hour) / line) as usize;
    let lines = wrap(&m.name, (w - 2.0 * side) / font, lines.max(1));
    for (i, text) in lines.iter().enumerate() {
        let at = (x + side, y + side + (i as f32 + 0.5) * line);
        c.text(text, at, 0.0, font, look.text);
    }
    let at = (x + side, y + h - side - line / 2.0);
    c.text(&m.hour, at, 0.0, font * 0.95, fade(look.text, 0.85));
}

/// 2×4: the month, from the 1st, with seven days to a line. The days gone by lose their frame
/// and show, fainter, what was done.
fn month(c: &mut Canvas, store: &Store, now: NaiveDateTime, look: Look) {
    let today = now.date();
    let first = view::first_of_month(today);
    let days = month_days(first);
    let lines = days.div_ceil(7) as f32;
    let s = (c.w / 554.0).min(c.h / 320.0).clamp(0.5, 1.1);
    let (pad, gap, head) = (12.0 * s, 6.0 * s, 18.0 * s);
    c.card(look);
    let w = (c.w - 2.0 * pad - 6.0 * gap) / 7.0;
    let h = (c.h - 2.0 * pad - head - lines * gap) / lines;
    for i in 0..days {
        let day = first + chrono::Days::new(u64::from(i));
        let x = pad + (i % 7) as f32 * (w + gap);
        if i < 7 {
            // Every column is one weekday, which changes with the month.
            let at = (x + w / 2.0, pad + head / 2.0);
            c.text(initial(day), at, 0.5, 12.5 * s, look.muted);
        }
        let y = pad + head + gap + (i / 7) as f32 * (h + gap);
        let marks = marks(store, day, now, look);
        let over = day < today && marks.iter().all(|m| m.done);
        let r = 12.0 * s;
        if day == today {
            c.fill(rounded(x, y, w, h, r), &paint(fade(look.text, 0.14)));
            c.stroke(
                rounded(x + 0.6, y + 0.6, w - 1.2, h - 1.2, r),
                &paint(look.accent),
                1.2,
            );
        } else if !over {
            let fill = if look.light {
                fade(0xFFFFFF, 0.6)
            } else {
                fade(0xFFFFFF, 0.05)
            };
            c.fill(rounded(x, y, w, h, r), &paint(fill));
            c.edge((x, y, w, h), r, look);
        }
        // The number, and below it a bar for each task, as long as there is height for both.
        let side = 6.0 * s;
        let font = (13.5 * s).min(h * 0.62);
        let above = (20.0 * s).min(h * 0.8);
        let bars = (h - side - above - gap).min(32.0 * s);
        let beside = bars < 3.0;
        let at = (x + side + 3.0 * s, y + 3.0 * s + above / 2.0);
        if day == today {
            let wide = if day.day() < 10 { above } else { above * 1.25 };
            c.fill(
                rounded(
                    x + side - 1.0 * s,
                    at.1 - above / 2.0,
                    wide,
                    above,
                    above / 2.0,
                ),
                &paint(look.accent),
            );
            let at = (x + side - 1.0 * s + wide / 2.0, at.1);
            c.text(&day.day().to_string(), at, 0.5, font, look.on_accent);
        } else {
            let ink = if over {
                fade(look.muted, 0.75)
            } else {
                look.text
            };
            c.text(&day.day().to_string(), at, 0.0, font, ink);
        }
        // On a very low widget they go beside the number.
        let area = if beside {
            let left = x + side + 24.0 * s;
            (left, y + h * 0.3, x + w - side - left, h * 0.4)
        } else {
            (x + side, y + above + gap, w - 2.0 * side, bars)
        };
        row_of(c, &marks, area, s, look);
    }
}

/// The tasks of a day side by side; the last place becomes a "+" if some are left out.
fn row_of(c: &mut Canvas, marks: &[Mark], (x, y, w, h): Area, s: f32, look: Look) {
    let gap = (3.0 * s).max(2.0);
    let room = (((w + gap) / (6.0 * s + gap)) as usize).max(1);
    let shown = marks.len().min(room);
    let one = (w - shown.saturating_sub(1) as f32 * gap) / shown.max(1) as f32;
    for (i, m) in marks[..shown].iter().enumerate() {
        let left = x + i as f32 * (one + gap);
        if i + 1 == room && marks.len() > room {
            let at = (left + one / 2.0, y + h / 2.0);
            c.text("+", at, 0.5, (15.0 * s).max(9.0), look.text);
        } else {
            let alpha = if m.done { 0.45 } else { 1.0 };
            c.piece((left, y, one, h), 6.0 * s, m.tint, alpha, look);
        }
    }
}

/// 1×1: how many tasks are left today, in the glass of the icon (`assets/icon.svg`).
fn number(c: &mut Canvas, n: usize) {
    let size = c.w.min(c.h);
    let (left, top) = ((c.w - size) / 2.0, (c.h - size) / 2.0);
    let at = |x: f32, y: f32, color: u32| (left + x * size, top + y * size, color);
    // The iPhone cuts the corners itself.
    let corner = if cfg!(target_os = "ios") { 0.0 } else { 0.24 };
    let square = || rounded(left, top, size, size, size * corner);
    c.fill(
        square(),
        &shade(at(0.0, 0.0, 0xFF3F6B50), at(0.16, 0.55, 0xFF23402F)),
    );
    let low = shade(at(0.16, 0.55, 0x0014271C), at(0.3, 1.0, 0xFF14271C));
    c.fill(square(), &low);
    let (x, y, _) = at(0.62, 0.9, 0);
    let glow = [(0.0, 107), (1.0, 0)]
        .map(|(place, alpha)| GradientStop::new(place, Color::from_rgba8(0x5F, 0xD3, 0x9A, alpha)));
    let centre = Point::from_xy(x, y);
    if let Some(shader) = RadialGradient::new(
        centre,
        0.0,
        centre,
        size * 0.7,
        glow.to_vec(),
        SpreadMode::Pad,
        Transform::identity(),
    ) {
        let glow = Paint {
            shader,
            anti_alias: true,
            ..Paint::default()
        };
        c.fill(square(), &glow);
    }
    let rim = shade(at(0.0, 0.0, 0x99FFFFFF), at(0.5, 0.5, 0x10FFFFFF));
    let line = size * 0.006;
    let inside = rounded(
        left + line / 2.0,
        top + line / 2.0,
        size - line,
        size - line,
        size * corner,
    );
    c.stroke(inside, &rim, line);

    let text = if n > 99 { "99+".into() } else { n.to_string() };
    let height = [0.69, 0.52, 0.375][text.len().min(3) - 1] * size;
    let digits = |dx: f32, dy: f32| {
        let (x, y, _) = at(0.5 + dx, 0.5 + dy, 0);
        letters(ROUND, &text, (x, y), 0.5, height, 0.05)
    };
    // The soft shadow, the tube of glass and the light on it, as in the icon.
    for spread in [0.115, 0.085, 0.055, 0.03] {
        c.stroke(digits(0.01, 0.035), &paint(0x2606120B), spread * size);
    }
    let body = shade(at(0.23, 0.18, 0xFFE2F2E3), at(0.72, 0.83, 0xFF74C596));
    let white = shade(at(0.23, 0.18, 0xFFFFFFFF), at(0.72, 0.83, 0xB0E6FFF0));
    c.stroke(digits(0.0, 0.0), &white, 0.036 * size);
    c.stroke(digits(0.0, 0.0), &body, 0.024 * size);
    c.fill(digits(0.0, 0.0), &body);
    // Darker inside, off the light: it is what gives the tube its volume.
    c.stroke(digits(0.004, 0.006), &paint(0x143F9468), 0.05 * size);
    c.fill(digits(0.004, 0.006), &paint(0x303F9468));
    c.stroke(digits(-0.004, -0.007), &paint(0x40FFFFFF), 0.009 * size);
}

// ---------------------------------------------------------------- doors to Kotlin and Swift

/// `Core.call` in `packaging/android/kotlin`.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
extern "system" fn Java_app_calma_todo_Core_call<'a>(
    mut env: jni::EnvUnowned<'a>,
    _: jni::objects::JClass<'a>,
    request: jni::objects::JByteArray<'a>,
) -> jni::objects::JByteArray<'a> {
    env.with_env(|env| -> Result<_, jni::errors::Error> {
        let request = env.convert_byte_array(&request)?;
        env.byte_array_from_slice(&call(&request))
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// `core` in `packaging/ios/Shared/Core.swift`. The answer is freed with `calma_free`.
///
/// # Safety
/// `request` must point to `len` bytes, and `out_len` to a place for the size of the answer.
#[cfg(target_os = "ios")]
#[unsafe(no_mangle)]
unsafe extern "C" fn calma_call(request: *const u8, len: usize, out_len: *mut usize) -> *mut u8 {
    // SAFETY: promised by the caller.
    let answer = call(unsafe { std::slice::from_raw_parts(request, len) }).into_boxed_slice();
    unsafe { *out_len = answer.len() };
    Box::into_raw(answer).cast()
}

/// # Safety
/// `answer` and `len` must come from one `calma_call`, and are used only once.
#[cfg(target_os = "ios")]
#[unsafe(no_mangle)]
unsafe extern "C" fn calma_free(answer: *mut u8, len: usize) {
    // SAFETY: promised by the caller.
    drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(answer, len)) });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::PALETTE;

    fn at(day: u32, hour: u32) -> NaiveDateTime {
        // 2026/12/23 is a Wednesday.
        let day = NaiveDate::from_ymd_opt(2026, 12, day).unwrap();
        day.and_hms_opt(hour, 0, 0).unwrap()
    }

    fn sample() -> Store {
        let mut s = Store::default();
        s.tag_colors.insert("home".into(), PALETTE[0]);
        s.tag_colors.insert("work".into(), PALETTE[2]);
        s.tag_colors.insert("study".into(), PALETTE[4]);
        let mut add = |name: &str, tag: &str, end: Option<NaiveDateTime>, repeat: Repeat| {
            s.upsert(Task {
                name: name.into(),
                tags: vec![tag.into()],
                end: end.filter(|_| repeat == Repeat::Never),
                start: end.filter(|_| repeat != Repeat::Never),
                created: Some(at(1, 0).date()),
                repeat,
                ..Task::default()
            })
        };
        add("Later", "work", Some(at(26, 9)), Repeat::Never);
        add("Overdue", "work", Some(at(21, 9)), Repeat::Never);
        add("Someday", "study", None, Repeat::Never);
        add("Tonight", "home", Some(at(23, 20)), Repeat::Never);
        add("Every day", "home", Some(at(1, 0)), Repeat::Anytime);
        s
    }

    fn titles(s: &Store, now: NaiveDateTime) -> Vec<String> {
        rows(s, now).into_iter().map(|r| r.title).collect()
    }

    #[test]
    fn the_list_follows_the_deadlines_and_keeps_what_was_ticked_today() {
        let (mut s, now) = (sample(), at(23, 10));
        let order = ["Overdue", "Tonight", "Every day", "Later", "Someday"];
        assert_eq!(titles(&s, now), order);
        for id in [2, 4, 5] {
            s.task_mut(id).unwrap().set_done(&[], true, now.date());
        }
        assert_eq!(titles(&s, now), order, "ticked rows stay in place");
        let list = rows(&s, now);
        assert_eq!(
            list.iter().map(|r| r.done).collect::<Vec<_>>(),
            [true, true, true, false, false]
        );
        assert_eq!(list[2].when, "Today");
        assert!(!list[0].late, "what is done is no longer overdue");
        // The next day only the repetition is back.
        assert_eq!(titles(&s, at(24, 10)), ["Every day", "Later", "Someday"]);
    }

    #[test]
    fn days_count_only_what_can_still_be_done() {
        let (mut s, today) = (sample(), at(23, 10).date());
        let n = |s: &Store, day: u32| due_on(s, at(day, 0).date(), today).len();
        assert_eq!([n(&s, 20), n(&s, 21), n(&s, 23), n(&s, 26)], [0, 1, 2, 2]);
        s.task_mut(5).unwrap().set_done(&[], true, today);
        assert_eq!([n(&s, 23), n(&s, 24)], [1, 1]);
        s.task_mut(4).unwrap().toggle_cancelled(today);
        assert_eq!(n(&s, 23), 0);
        assert_eq!(by_tag(&s, today), [("work", 2), ("study", 1)]);
    }

    #[test]
    fn only_encouraging_facts_are_shown() {
        let (mut s, now) = (sample(), at(23, 10));
        assert_eq!(fact(&s, now, DARK).value, "Soon");
        for id in 1..=4 {
            let t = s.task_mut(id).unwrap();
            t.end = Some(at(2, 9));
            t.done = Some(at(20, 0).date()); // all of them late
        }
        let seen: BTreeSet<String> = (0..200)
            .map(|i| fact(&s, now + chrono::Duration::minutes(30 * i), DARK).label)
            .collect();
        assert!(seen.len() > 1, "it changes: {seen:?}");
        for bad in ["Longest delay", "Waiting the longest", "On time"] {
            assert!(!seen.contains(bad), "{bad}");
        }
    }

    #[test]
    fn a_tick_from_a_widget_reaches_the_app() {
        let dir = std::env::temp_dir().join(format!("calma-widget-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let request = |rest: &str| {
            let json = format!("{{\"dir\":{:?},{rest}}}", dir.display().to_string());
            call(json.as_bytes())
        };
        assert_eq!(request("\"what\":\"tick\",\"id\":3"), b"", "no file yet");
        let storage::Open::Ready(app, ..) = storage::open(Some(dir.clone())) else {
            panic!("a phone has no lock");
        };
        app.save(&sample()).unwrap();
        assert!(app.reload().is_none(), "the app knows what it wrote itself");
        std::thread::sleep(std::time::Duration::from_millis(20));

        assert_eq!(request("\"what\":\"tick\",\"id\":3"), b"ok");
        let store = app.reload().expect("written by the widget");
        assert!(store.task(3).unwrap().is_done(&[], now().date()));
        assert!(app.reload().is_none());
        assert_eq!(request("\"what\":\"tick\",\"id\":3"), b"ok");
        assert_eq!(request("\"what\":\"tick\",\"id\":99"), b"");

        // A damaged file is left for the app to report.
        std::fs::write(dir.join("tarefas.json"), "{oops").unwrap();
        assert_eq!(request("\"what\":\"tick\",\"id\":3"), b"");
        assert!(!request("\"what\":\"list\"").is_empty());
        assert_eq!(std::fs::read(dir.join("tarefas.json")).unwrap(), b"{oops");
        std::fs::remove_dir_all(dir).unwrap();
        assert_eq!(call(b"nonsense"), b"");
    }

    #[test]
    fn a_day_shows_what_is_left_and_what_was_done() {
        let (mut s, now) = (sample(), at(23, 10));
        let day = |s: &Store, day| -> Vec<(String, String, bool)> {
            let marks = marks(s, at(day, 0).date(), now, DARK);
            marks
                .into_iter()
                .map(|m| (m.name, m.hour, m.done))
                .collect()
        };
        let one = |name: &str, hour: &str, done| (name.to_string(), hour.to_string(), done);
        // What has an hour comes first; a daily task at any time has none.
        let today = [one("Tonight", "20h00", false), one("Every day", "", false)];
        assert_eq!(day(&s, 23), today);
        assert_eq!(day(&s, 21), [one("Overdue", "09h00", false)]);
        assert_eq!(marks(&s, at(21, 0).date(), now, DARK)[0].tint, DARK.late);
        s.task_mut(2).unwrap().done = Some(at(22, 0).date());
        assert_eq!(day(&s, 21), []);
        assert_eq!(day(&s, 22), [one("Overdue", "", true)]);
    }

    #[test]
    fn names_wrap_and_are_cut() {
        assert_eq!(wrap("Call the bank", 100.0, 1), ["Call the bank"]);
        assert_eq!(wrap("Call the bank", 4.5, 3), ["Call the", "bank"]);
        let cut = wrap("Prepare the presentation", 6.0, 1);
        assert!(cut.len() == 1 && cut[0].ends_with('…'), "{cut:?}");
        // The font has no such letters: only the hour is shown.
        assert!(wrap("電話 1", 100.0, 1).is_empty());
        assert!(wrap("", 1.0, 1).is_empty());
    }

    #[test]
    fn colours_are_those_of_the_theme() {
        let theme = include_str!("../ui/theme.slint");
        for l in [DARK, LIGHT] {
            for c in [l.bg, l.node, l.text, l.muted, l.late, l.accent, l.on_accent] {
                let hex = format!("#{:06x}", c & 0xFF_FFFF);
                assert!(theme.contains(&hex), "{hex}");
            }
        }
    }

    /// Draws every widget at several sizes. With CALMA_SHOTS=<folder>, keeps the pictures.
    #[test]
    fn every_widget_can_be_drawn() {
        let mut s = sample();
        s.tag_colors.insert("garden".into(), PALETTE[3]);
        s.tag_colors.insert("sport".into(), PALETTE[1]);
        for i in 0..40 {
            s.upsert(Task {
                name: "More".into(),
                tags: vec![["home", "work", "study", "garden", "sport"][i % 5].into()],
                end: Some(at([24, 24, 24, 25, 25, 26, 28, 24][i % 8], 9)),
                ..Task::default()
            });
        }
        let folder = std::env::var_os("CALMA_SHOTS").map(PathBuf::from);
        for light in [false, true] {
            s.light = light;
            let look = if light { LIGHT } else { DARK };
            for (name, w, h) in [
                ("ring", 110.0, 110.0),
                ("ring", 170.0, 200.0),
                ("week", 250.0, 40.0),
                ("week", 340.0, 90.0),
                ("week", 388.0, 214.0),
                ("month", 250.0, 110.0),
                ("month", 340.0, 190.0),
                ("month", 170.0, 400.0),
                ("count", 40.0, 40.0),
                ("count", 70.0, 90.0),
            ] {
                let mut c = Canvas::new(w, h, 3.0).unwrap();
                match name {
                    "ring" => ring(&mut c, &s, at(23, 10), look),
                    "week" => week(&mut c, &s, at(23, 10), look),
                    "month" => month(&mut c, &s, at(23, 10), look),
                    _ => number(&mut c, [2, 14, 120][(w as usize / 40 + light as usize) % 3]),
                }
                assert!(c.map.pixels().iter().any(|p| p.alpha() > 0), "{name}");
                if let Some(dir) = &folder {
                    let file = format!("{name}-{w}x{h}-{}.png", if light { "l" } else { "d" });
                    c.map.save_png(dir.join(file)).unwrap();
                }
            }
        }
        // Sizes that a launcher could send by mistake.
        for (w, h, scale) in [(0.0, 0.0, 0.0), (1e9, 1.0, 4.0), (-5.0, f32::NAN, 1.0)] {
            if let Some(mut c) = Canvas::new(w, h, scale) {
                ring(&mut c, &s, at(23, 10), DARK);
                week(&mut c, &s, at(23, 10), DARK);
                month(&mut c, &s, at(23, 10), DARK);
                number(&mut c, 0);
            }
        }
        let text = words(What::Week, &s, at(23, 10));
        assert!(
            text.starts_with("Next 7 days, Today: 2, Tomorrow: "),
            "{text}"
        );
    }
}
