//! What the home screen widgets show, for Android and iOS. The drawings are made here, so
//! that both phones match; Kotlin and Swift only put them on the screen.

use crate::model::{Repeat, Store, Task, now};
use crate::{filter, stats, storage, view, wrapped};
use chrono::{Datelike, NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::PathBuf;
use tiny_skia::*;
use ttf_parser::{Face, OutlineBuilder};

const FONT: &[u8] = include_bytes!("../assets/Fredoka-Bold.ttf");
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
    text: u32,
    muted: u32,
    warn: u32,
    line: u32,
    #[serde(skip)]
    square: u32,
    #[serde(skip)]
    accent: u32,
    #[serde(skip)]
    on_accent: u32,
}

const DARK: Look = Look {
    light: false,
    bg: 0xFF1C2E22,
    text: 0xFFE3F0E3,
    muted: 0xFFCFE0C9,
    warn: 0xFFFFD0BD,
    line: 0xFF7FB285,
    square: 0xFF2D4534,
    accent: 0xFF7FB285,
    on_accent: 0xFF1C2E22,
};
const LIGHT: Look = Look {
    light: true,
    bg: 0xFFCFE0C9,
    text: 0xFF1C2E22,
    muted: 0xFF2D4534,
    warn: 0xFF7A2A0F,
    line: 0xFF42634B,
    square: 0xFFE3F0E3,
    accent: 0xFF1C2E22,
    on_accent: 0xFFE3F0E3,
};

/// The slices of the wheel (dark, light): eight greens as unlike one another as greens can be,
/// also for readers with colour vision deficiency.
const GREENS: [[u32; 8]; 2] = [
    [
        0xFF7FB285, 0xFFABFE9E, 0xFF1C7F02, 0xFF648A79, 0xFFADD5C2, 0xFF7BD86C, 0xFF47A438,
        0xFF2B795C,
    ],
    [
        0xFF42634B, 0xFF002619, 0xFF3A982A, 0xFF0C4502, 0xFF587E6D, 0xFF2C7D1F, 0xFF185D0B,
        0xFF2C5041,
    ],
];

impl Look {
    /// The green of a tag in the wheel, by its place in the alphabet, so that it stays the same.
    fn green(&self, store: &Store, tag: &str) -> u32 {
        let place = filter::tags(store).iter().position(|t| t == tag);
        GREENS[usize::from(self.light)][place.unwrap_or(0) % 8]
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
                What::Week => week(&mut c, &store, now.date(), look),
                What::Month => month(&mut c, &store, now.date(), look),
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
    let mut list: Vec<(Option<NaiveDateTime>, &Task)> = store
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
            (undone.deadline(now), t)
        })
        .collect();
    list.sort_by_key(|(deadline, t)| (deadline.is_none(), *deadline, t.id));
    let look = if store.light { LIGHT } else { DARK };
    list.into_iter()
        .take(ROWS)
        .map(|(deadline, t)| {
            let done = t.own_done(&[], today);
            Row {
                id: t.id,
                title: t.name.clone(),
                when: match deadline {
                    Some(d) if t.repeat == Repeat::Anytime => view::day_name(d.date(), today),
                    Some(d) => view::moment(d, today),
                    None => "No deadline".into(),
                },
                color: look.tag(store.color_of(t.primary_tag())),
                done,
                late: !done && deadline.is_some_and(|d| d < now),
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

    fn dot(&mut self, x: f32, y: f32, r: f32, color: u32) {
        self.fill(PathBuilder::from_circle(x, y, r), &paint(color));
    }

    /// Text centred on (x, y), by the height of its capitals.
    fn text(&mut self, text: &str, (x, y): (f32, f32), size: f32, color: u32) {
        self.fill(letters(text, x, y, size), &paint(color));
    }
}

fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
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

/// An arc in turns (0 to 1), clockwise from the top.
fn arc(x: f32, y: f32, r: f32, from: f32, to: f32) -> Option<Path> {
    let steps = ((to - from) * 180.0).ceil().max(1.0);
    let mut p = PathBuilder::new();
    for i in 0..=steps as u32 {
        let a = (from + (to - from) * i as f32 / steps) * std::f32::consts::TAU;
        let (px, py) = (x + r * a.sin(), y - r * a.cos());
        if i == 0 {
            p.move_to(px, py);
        } else {
            p.line_to(px, py);
        }
    }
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

/// The outline of the text. Only digits, "+" and initials are drawn; what the user writes
/// goes to the phone as text, in its own font.
fn letters(text: &str, x: f32, y: f32, size: f32) -> Option<Path> {
    let face = Face::parse(FONT, 0).ok()?;
    let k = size / f32::from(face.units_per_em());
    let glyphs: Vec<_> = text
        .chars()
        .filter_map(|c| face.glyph_index(c))
        .map(|g| (g, f32::from(face.glyph_hor_advance(g).unwrap_or(0)) * k))
        .collect();
    let width: f32 = glyphs.iter().map(|g| g.1).sum();
    let capital = f32::from(face.capital_height().unwrap_or(700)) * k;
    let mut pen = Pen {
        path: PathBuilder::new(),
        x: x - width / 2.0,
        y: y + capital / 2.0,
        k,
    };
    for (glyph, advance) in glyphs {
        face.outline_glyph(glyph, &mut pen);
        pen.x += advance;
    }
    pen.path.finish()
}

/// 2×2: only the wheel, with one slice per tag.
fn ring(c: &mut Canvas, store: &Store, now: NaiveDateTime, look: Look) {
    let (x, y) = (c.w / 2.0, c.h / 2.0);
    let size = c.w.min(c.h);
    c.dot(x, y, size / 2.0, look.bg);
    let (r, width) = (size * 0.35, size * 0.17);
    let tags = by_tag(store, now.date());
    let total: usize = tags.iter().map(|t| t.1).sum();
    if tags.len() < 2 {
        let color = tags.first().map_or(look.square, |t| look.green(store, t.0));
        c.stroke(PathBuilder::from_circle(x, y, r), &paint(color), width);
        return;
    }
    let mut from = 0.0;
    for (tag, n) in tags {
        let to = from + n as f32 / total as f32;
        // Thin slices keep half of their size, however many there are.
        let gap = (0.012_f32).min((to - from) / 2.0) / 2.0;
        let slice = arc(x, y, r, from + gap, to - gap);
        c.stroke(slice, &paint(look.green(store, tag)), width);
        from = to;
    }
}

/// From one dot to the next, in radii.
const DOT_STEP: f32 = 2.9;

/// Columns and lines of dots of radius `r` that fit in the area.
fn fit(w: f32, h: f32, r: f32) -> (usize, usize) {
    let along = |room: f32| ((room - 2.0 * r) / (r * DOT_STEP)).max(0.0) as usize + 1;
    (along(w), along(h))
}

/// As many dots as fit in the area, centred; the last place becomes a "+" if some are left out.
fn dots(c: &mut Canvas, colors: &[u32], area: Area, r: f32, ink: u32) {
    let (x, y, w, h) = area;
    let step = r * DOT_STEP;
    let (columns, lines) = fit(w, h, r);
    let room = columns * lines;
    let shown = colors.len().min(room);
    let used = shown.div_ceil(columns);
    let top = y + h / 2.0 - used.saturating_sub(1) as f32 * step / 2.0;
    for (i, line) in colors[..shown].chunks(columns).enumerate() {
        let left = x + w / 2.0 - (line.len() - 1) as f32 * step / 2.0;
        for (j, &color) in line.iter().enumerate() {
            let (x, y) = (left + j as f32 * step, top + i as f32 * step);
            if i * columns + j + 1 < room || colors.len() <= room {
                c.dot(x, y, r, color);
                continue;
            }
            let arm = r * 1.1;
            let mut plus = PathBuilder::new();
            plus.move_to(x - arm, y);
            plus.line_to(x + arm, y);
            plus.move_to(x, y - arm);
            plus.line_to(x, y + arm);
            c.stroke(plus.finish(), &paint(ink), r * 0.8);
        }
    }
}

fn card(c: &mut Canvas, look: Look) {
    let path = rounded(0.0, 0.0, c.w, c.h, 22.0_f32.min(c.h / 2.0));
    c.fill(path, &paint(look.bg));
}

fn initial(day: NaiveDate) -> &'static str {
    ["M", "T", "W", "T", "F", "S", "S"][day.weekday().num_days_from_monday() as usize]
}

/// (left, top, width, height)
type Area = (f32, f32, f32, f32);

/// Below this height, a day shows only its dots.
const MINI: f32 = 27.0;

/// How the days of a widget are drawn: all alike, so that they can be compared.
struct Days {
    w: f32,
    h: f32,
    /// Height of the letters of the sign; 0 if there is none.
    sign: f32,
    /// Radius of the dots.
    dot: f32,
}

impl Days {
    /// `busiest`: the most tasks in one day. The dots are as large as that day allows.
    fn new(w: f32, h: f32, busiest: usize) -> Days {
        let sign = if h < MINI {
            0.0
        } else {
            h.min(60.0) * 0.12 + 5.5
        };
        let mut days = Days {
            w,
            h,
            sign,
            dot: 4.2,
        };
        let least = if h < MINI { 1.7 } else { 2.1 };
        let (_, _, w, h) = days.room(0.0, 0.0);
        while days.dot > least {
            let (columns, lines) = fit(w, h, days.dot);
            if columns * lines >= busiest {
                break;
            }
            days.dot = (days.dot - 0.1).max(least);
        }
        days
    }

    /// Where the dots of a day go.
    fn room(&self, x: f32, y: f32) -> Area {
        let top = if self.sign > 0.0 {
            6.0 + self.sign * 0.7
        } else {
            2.5
        };
        (x + 3.0, y + top, self.w - 6.0, self.h - top - 3.0)
    }

    /// A small sign in the corner and the dots below. Today is filled in.
    fn draw(&self, c: &mut Canvas, (x, y): (f32, f32), sign: &str, day: &Day, look: Look) {
        let (fill, ink) = if day.today {
            (look.accent, look.on_accent)
        } else {
            (look.square, look.text)
        };
        let corner = self.w.min(self.h) * 0.24;
        c.fill(rounded(x, y, self.w, self.h, corner), &paint(fill));
        if self.sign > 0.0
            && let Some(path) = letters(sign, 0.0, y + 4.5 + self.sign * 0.35, self.sign)
        {
            // Against the left side, whatever the width of the sign.
            let left = Transform::from_translate(x + 4.5 - path.bounds().left(), 0.0);
            c.fill(path.transform(left), &paint(ink));
        }
        let colors: Vec<u32> = if day.today {
            vec![ink; day.colors.len()]
        } else {
            day.colors.iter().map(|&color| look.tag(color)).collect()
        };
        dots(c, &colors, self.room(x, y), self.dot, ink);
    }
}

struct Day {
    date: NaiveDate,
    today: bool,
    /// The tag colours of what is still to be done.
    colors: Vec<u32>,
}

/// `n` days in a row, and the most tasks that one of them has.
fn days(store: &Store, first: NaiveDate, n: u32, today: NaiveDate) -> (Vec<Day>, usize) {
    let days: Vec<Day> = (0..n)
        .map(|i| first + chrono::Days::new(u64::from(i)))
        .map(|date| Day {
            date,
            today: date == today,
            colors: due_on(store, date, today)
                .iter()
                .map(|t| store.color_of(t.primary_tag()))
                .collect(),
        })
        .collect();
    let busiest = days.iter().map(|d| d.colors.len()).max().unwrap_or(0);
    (days, busiest)
}

/// 1×4: today and the next six days.
fn week(c: &mut Canvas, store: &Store, today: NaiveDate, look: Look) {
    const PAD: f32 = 7.0;
    const GAP: f32 = 4.0;
    card(c, look);
    let (days, busiest) = days(store, today, 7, today);
    let (w, h) = ((c.w - 2.0 * PAD - 6.0 * GAP) / 7.0, c.h - 2.0 * PAD);
    let grid = Days::new(w, h, busiest);
    for (i, day) in days.iter().enumerate() {
        let x = PAD + i as f32 * (w + GAP);
        grid.draw(c, (x, PAD), initial(day.date), day, look);
    }
}

/// 2×4: the month, from the 1st, with seven days to a line.
fn month(c: &mut Canvas, store: &Store, today: NaiveDate, look: Look) {
    const PAD: f32 = 7.0;
    const GAP: f32 = 3.0;
    const TOP: f32 = 10.0;
    card(c, look);
    let first = view::first_of_month(today);
    let (days, busiest) = days(store, first, month_days(first), today);
    let lines = days.len().div_ceil(7) as f32;
    let w = (c.w - 2.0 * PAD - 6.0 * GAP) / 7.0;
    let h = (c.h - 2.0 * PAD - TOP - (lines - 1.0) * GAP) / lines;
    let grid = Days::new(w, h, busiest);
    for (i, day) in days.iter().enumerate() {
        let x = PAD + (i % 7) as f32 * (w + GAP);
        if i < 7 {
            // Every column is one weekday, which changes with the month.
            let place = (x + w / 2.0, PAD + TOP / 2.0 - 1.0);
            c.text(initial(day.date), place, 8.0, look.muted);
        }
        let y = PAD + TOP + (i / 7) as f32 * (h + GAP);
        grid.draw(c, (x, y), &(i + 1).to_string(), day, look);
    }
}

/// 1×1: how many tasks are left today, drawn like the C of the icon (`assets/icon.svg`).
fn number(c: &mut Canvas, n: usize) {
    let size = c.w.min(c.h);
    let (left, top) = ((c.w - size) / 2.0, (c.h - size) / 2.0);
    let at = |x: f32, y: f32| Point::from_xy(left + x * size, top + y * size);
    let color = |argb: u32| {
        let [a, r, g, b] = argb.to_be_bytes();
        Color::from_rgba8(r, g, b, a)
    };
    let shade = |from: (Point, u32), to: (Point, u32)| Paint {
        shader: LinearGradient::new(
            from.0,
            to.0,
            vec![
                GradientStop::new(0.0, color(from.1)),
                GradientStop::new(1.0, color(to.1)),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        )
        .unwrap_or(Shader::SolidColor(color(from.1))),
        anti_alias: true,
        ..Paint::default()
    };
    let square = rounded(left, top, size, size, size * 0.233);
    let background = shade((at(0.0, 0.0), 0xFF3F5746), (at(0.35, 1.0), 0xFF1C2E22));
    c.fill(square, &background);

    let text = if n > 99 { "99+".into() } else { n.to_string() };
    let height = [0.74, 0.62, 0.42][text.len().min(3) - 1] * size;
    let (x, y) = (left + size / 2.0, top + size / 2.0);
    // The soft shadow, the dark edge and the light face, all shifted as in the icon.
    for spread in [0.10, 0.07, 0.04, 0.015] {
        let shadow = letters(&text, x + 0.012 * size, y + 0.035 * size, height);
        c.stroke(shadow, &paint(0x1A0A140D), spread * size);
    }
    let edge = letters(&text, x + 0.008 * size, y + 0.012 * size, height);
    c.stroke(edge.clone(), &paint(0xFF42634B), 0.012 * size);
    c.fill(edge, &paint(0xFF42634B));
    let face = shade((at(0.23, 0.2), 0xFFCFE0C9), (at(0.74, 0.82), 0xFF7FB285));
    c.fill(letters(&text, x, y, height), &face);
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
    fn colours_are_those_of_the_theme() {
        let theme = include_str!("../ui/theme.slint");
        for l in [DARK, LIGHT] {
            let all = [l.bg, l.text, l.muted, l.warn, l.line];
            for c in all.into_iter().chain([l.square, l.accent, l.on_accent]) {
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
                ("month", 250.0, 110.0),
                ("month", 340.0, 190.0),
                ("month", 170.0, 400.0),
                ("count", 40.0, 40.0),
                ("count", 70.0, 90.0),
            ] {
                let mut c = Canvas::new(w, h, 3.0).unwrap();
                match name {
                    "ring" => ring(&mut c, &s, at(23, 10), look),
                    "week" => week(&mut c, &s, at(23, 10).date(), look),
                    "month" => month(&mut c, &s, at(23, 10).date(), look),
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
                week(&mut c, &s, at(23, 10).date(), DARK);
                month(&mut c, &s, at(23, 10).date(), DARK);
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
