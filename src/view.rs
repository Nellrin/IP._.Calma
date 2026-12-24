//! From the model to the rows, cells and bars that the interface shows.

use crate::model::*;
use crate::ui::{
    AgendaItem, DayCell, HourLine, Row, StepRow, WeekBar, WeekChip, WeekDay, WeekMore,
};
use chrono::{Datelike, Days, NaiveDate, NaiveDateTime, Timelike};
use slint::{Color, ModelRc, SharedString, VecModel};
use std::cmp::Reverse;
use std::collections::BTreeSet;

pub const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// What has been unfolded: tasks (empty path) and steps. Everything starts folded.
pub type Open = BTreeSet<(u64, Path)>;

pub fn rgb(c: u32) -> Color {
    Color::from_rgb_u8((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

pub fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(items))
}

pub fn path_text(path: &[usize]) -> SharedString {
    let parts: Vec<String> = path.iter().map(usize::to_string).collect();
    parts.join(".").into()
}

pub fn parse_path(text: &str) -> Path {
    text.split('.').filter_map(|p| p.parse().ok()).collect()
}

pub fn monday(d: NaiveDate) -> NaiveDate {
    d - Days::new(d.weekday().num_days_from_monday() as u64)
}

pub fn first_of_month(d: NaiveDate) -> NaiveDate {
    d.with_day(1).unwrap_or(d)
}

pub fn day_name(d: NaiveDate, today: NaiveDate) -> String {
    match (d - today).num_days() {
        -1 => "Yesterday".into(),
        0 => "Today".into(),
        1 => "Tomorrow".into(),
        _ => fmt_date(d),
    }
}

pub fn moment(d: NaiveDateTime, today: NaiveDate) -> String {
    format!("{} {}", day_name(d.date(), today), fmt_time(d.time()))
}

/// "daily", "weekly", "every 2 weeks"...
fn rhythm(t: &Task) -> String {
    let (one, many) = match t.every {
        Every::Day => ("daily", "days"),
        Every::Week => ("weekly", "weeks"),
        Every::Month => ("monthly", "months"),
        Every::Year => ("yearly", "years"),
    };
    match t.interval {
        0 | 1 => one.into(),
        n => format!("every {n} {many}"),
    }
}

/// "Today 14h00 – 15h00 · daily · home".
fn meta(t: &Task, now: NaiveDateTime) -> String {
    let today = now.date();
    let mut parts = Vec::new();
    match t.repeat {
        Repeat::At(at) => {
            let day = t.deadline(now).map_or(today, |d| d.date());
            let until = t.until.map(|u| format!(" – {}", fmt_time(u)));
            parts.push(format!(
                "{} {}{}",
                day_name(day, today),
                fmt_time(at),
                until.unwrap_or_default()
            ));
            parts.push(rhythm(t));
        }
        Repeat::Anytime => {
            // Apart from daily tasks, the next date is what matters.
            if t.every != Every::Day || t.interval > 1 {
                parts.extend(t.deadline(now).map(|d| day_name(d.date(), today)));
            }
            parts.push(format!("{}, any time", rhythm(t)));
        }
        Repeat::Never => parts.extend(match (t.start, t.end) {
            (Some(s), Some(e)) if s.date() == e.date() => {
                Some(format!("{} – {}", moment(s, today), fmt_time(e.time())))
            }
            (Some(s), Some(e)) => Some(format!("{} → {}", moment(s, today), moment(e, today))),
            (Some(s), None) => Some(moment(s, today)),
            (None, Some(e)) => Some(format!("due {}", moment(e, today))),
            (None, None) => None,
        }),
    }
    if !t.tags.is_empty() {
        parts.push(t.tags.join(", "));
    }
    parts.join(" · ")
}

fn bucket(deadline: Option<NaiveDateTime>, now: NaiveDateTime) -> &'static str {
    let Some(d) = deadline else {
        return "No deadline";
    };
    if d < now {
        return "Overdue";
    }
    match (d.date() - now.date()).num_days() {
        0 => "Today",
        1 => "Tomorrow",
        2..=6 => "Next 7 days",
        _ => "Later",
    }
}

fn header(title: &str, color: Color, late: bool) -> Row {
    Row {
        title: title.into(),
        color,
        late,
        ..Row::default()
    }
}

/// The time of a node: what is left ("19h30") and, once some is done, out of how much.
fn hours(t: &Task, path: &[usize], today: NaiveDate) -> (SharedString, SharedString) {
    match t.time(path, today) {
        (0, _) => Default::default(),
        (total, 0) => (fmt_minutes(total).into(), SharedString::new()),
        (total, left) if left == total => (fmt_minutes(total).into(), SharedString::new()),
        (total, left) => (
            fmt_minutes(left).into(),
            format!("of {}", fmt_minutes(total)).into(),
        ),
    }
}

/// The row of a task (empty path) or of a step.
fn node(t: &Task, path: &[usize], color: Color, today: NaiveDate) -> Row {
    let step = t.step(path);
    let (done, total) = t.progress(path, today);
    let (hours, whole) = hours(t, path, today);
    Row {
        kind: if step.is_some() { 2 } else { 1 },
        id: t.id as i32,
        path: path_text(path),
        depth: path.len() as i32,
        title: step.map_or(t.name.as_str(), |s| s.title.as_str()).into(),
        color,
        done: t.is_done(path, today),
        hours,
        whole,
        progress: if total > 0 {
            format!("{done}/{total}").into()
        } else {
            SharedString::new()
        },
        collapsed: true,
        ..Row::default()
    }
}

/// Adds what is unfolded below the last row, which is the node at `path`. With `whole`,
/// unfolding the task shows every step at once.
fn unfold(
    rows: &mut Vec<Row>,
    t: &Task,
    path: &mut Path,
    open: &Open,
    today: NaiveDate,
    whole: bool,
) {
    if !(open.contains(&(t.id, path.clone())) || whole && !path.is_empty()) {
        return;
    }
    let Some(head) = rows.last_mut() else { return };
    head.collapsed = false;
    let (color, late) = (head.color, head.late);
    let steps = t.step(path).map_or(&t.steps, |s| &s.steps);
    for i in 0..steps.len() {
        path.push(i);
        let mut row = node(t, path, color, today);
        row.late = late;
        if whole {
            row.progress = SharedString::new();
        }
        rows.push(row);
        unfold(rows, t, path, open, today, whole);
        path.pop();
    }
}

/// Which branches open and close at each row. With `by_day`, the groups are days and the
/// background band alternates; grouped by tag, the background stays.
fn layout(rows: &mut [Row], by_day: bool) {
    let mut light = false;
    let mut groups = 0;
    for row in rows.iter_mut() {
        if row.kind == 0 {
            // "Overdue" starts on the light band, so that "Today" is always on the dark one.
            light = by_day && if groups == 0 { row.late } else { !light };
            groups += 1;
        }
        row.light = light;
    }
    for i in 1..rows.len() {
        rows[i - 1].next = rows[i].depth;
        rows[i].prev = rows[i - 1].depth;
    }
    for task in rows.chunk_by_mut(|_, next| next.depth > 0) {
        let deepest = task.iter().map(|r| r.depth).max().unwrap_or(0);
        task.iter_mut().for_each(|r| r.deepest = deepest);
    }
}

/// The to-do list and the number of tasks in it. A completed step stays where it is until
/// the whole task is done; `linger` holds the tasks just ticked, which stay a moment longer.
pub fn timeline(
    store: &Store,
    open: &Open,
    linger: &[u64],
    now: NaiveDateTime,
) -> (Vec<Row>, usize) {
    let today = now.date();
    let mut list: Vec<&Task> = store
        .tasks
        .iter()
        .filter(|t| {
            t.cancelled.is_none()
                && !t.series_over(today)
                && (!t.own_done(&[], today) || linger.contains(&t.id))
        })
        .collect();
    list.sort_by_cached_key(|t| {
        let tag = if store.sort_by_tag {
            (t.tags.is_empty(), t.primary_tag().to_lowercase())
        } else {
            (false, String::new())
        };
        let deadline = t.deadline(now);
        (tag, deadline.is_none(), deadline, t.id)
    });

    let mut rows = Vec::new();
    let mut group = String::new();
    for t in &list {
        let deadline = t.deadline(now);
        let color = rgb(store.color_of(t.primary_tag()));
        let late = deadline.is_some_and(|d| d < now);
        let title = if store.sort_by_tag {
            t.primary_tag()
        } else {
            bucket(deadline, now)
        };
        if title != group {
            group = title.to_string();
            let group_color = if store.sort_by_tag {
                color
            } else {
                Color::default() // transparent: the interface uses the theme accent
            };
            rows.push(header(title, group_color, title == "Overdue"));
        }
        rows.push(Row {
            meta: meta(t, now).into(),
            desc: t.desc.lines().next().unwrap_or_default().into(),
            late,
            ..node(t, &[], color, today)
        });
        unfold(&mut rows, t, &mut Path::new(), open, today, false);
    }
    layout(&mut rows, !store.sort_by_tag);
    (rows, list.len())
}

/// The completed tasks, by tag, and how many there are.
pub fn completed(
    store: &Store,
    open: &Open,
    linger: &[u64],
    today: NaiveDate,
) -> (Vec<Row>, usize) {
    let mut list: Vec<&Task> = store
        .tasks
        .iter()
        .filter(|t| t.cancelled.is_none() && t.own_done(&[], today) && !linger.contains(&t.id))
        .collect();
    list.sort_by_cached_key(|t| (t.tags.is_empty(), t.primary_tag().to_lowercase(), t.id));

    let mut rows = Vec::new();
    let mut group = None;
    for t in &list {
        let tag = t.primary_tag();
        let color = rgb(store.color_of(tag));
        if group != Some(tag) {
            group = Some(tag);
            rows.push(header(tag, color, false));
        }
        let day = t.done.map(|d| format!("Completed on {}", fmt_date(d)));
        rows.push(Row {
            meta: day.unwrap_or_default().into(),
            ..node(t, &[], color, today)
        });
        unfold(&mut rows, t, &mut Path::new(), open, today, true);
    }
    // At the end, newest first: the circle resumes the task.
    let mut dropped: Vec<(&Task, NaiveDate)> = store
        .tasks
        .iter()
        .filter_map(|t| t.cancelled.map(|day| (t, day)))
        .collect();
    dropped.sort_by_key(|&(t, day)| (Reverse(day), t.id));
    if !dropped.is_empty() {
        rows.push(header("Cancelled", Color::default(), false));
    }
    for (t, day) in dropped {
        rows.push(Row {
            kind: 1,
            id: t.id as i32,
            title: t.name.as_str().into(),
            meta: format!("Cancelled on {}", fmt_date(day)).into(),
            color: rgb(store.color_of(t.primary_tag())),
            done: true,
            ..Row::default()
        });
    }
    layout(&mut rows, false);
    (rows, list.len())
}

// ---------------------------------------------------------------- calendar

fn done_on(t: &Task, day: NaiveDate, today: NaiveDate) -> bool {
    if t.repeats() {
        day == today && t.own_done(&[], today)
    } else {
        t.done.is_some()
    }
}

/// Colour of the dot or bar; faded if already done on that day.
fn task_color(store: &Store, t: &Task, day: NaiveDate, today: NaiveDate) -> Color {
    let color = rgb(store.color_of(t.primary_tag()));
    if done_on(t, day, today) {
        color.with_alpha(0.45)
    } else {
        color
    }
}

pub fn month_title(month: NaiveDate) -> String {
    format!("{} {}", MONTHS[month.month0() as usize], month.year())
}

/// The 6 weeks of a month. With `store`, each day gets its task dots.
pub fn month_cells(
    month: NaiveDate,
    picked: Option<NaiveDate>,
    today: NaiveDate,
    store: Option<&Store>,
) -> Vec<DayCell> {
    const DOTS: usize = 3;
    let first = monday(first_of_month(month));
    (0..42)
        .map(|i| {
            let day = first + Days::new(i);
            let colors: Vec<Color> = store.map_or_else(Vec::new, |s| {
                s.tasks
                    .iter()
                    .filter(|t| t.occurs_on(day))
                    .map(|t| task_color(s, t, day, today))
                    .collect()
            });
            DayCell {
                day: day.day().to_string().into(),
                date: fmt_date(day).into(),
                inside: day.month() == month.month(),
                today: day == today,
                picked: Some(day) == picked,
                more: colors.len().saturating_sub(DOTS) as i32,
                dots: model(colors.into_iter().take(DOTS).collect()),
            }
        })
        .collect()
}

fn day_hours(t: &Task, day: NaiveDate) -> String {
    let Some((a, b)) = t.segment(day) else {
        return "any time".into();
    };
    match (t.repeats(), t.start, t.end) {
        (false, None, _) => format!("due at {}", fmt_hm(b)),
        (false, _, None) => format!("at {}", fmt_hm(a)),
        _ if a == 0 && b == 1440 => "all day".into(),
        _ if b == 1440 => format!("from {}", fmt_hm(a)),
        _ if a == 0 && !t.repeats() => format!("until {}", fmt_hm(b)),
        _ => format!("{} – {}", fmt_hm(a), fmt_hm(b)),
    }
}

fn weekday(d: NaiveDate) -> &'static str {
    WEEKDAYS[d.weekday().num_days_from_monday() as usize]
}

pub fn agenda_title(d: NaiveDate) -> String {
    format!(
        "{}, {} {}",
        weekday(d),
        d.day(),
        MONTHS[d.month0() as usize]
    )
}

/// "Thursday, 24 December 2026".
pub fn day_title(d: NaiveDate) -> String {
    format!("{}, {} {}", d.format("%A"), d.day(), month_title(d))
}

pub fn agenda(store: &Store, day: NaiveDate, today: NaiveDate) -> Vec<AgendaItem> {
    let mut list: Vec<&Task> = store.tasks.iter().filter(|t| t.occurs_on(day)).collect();
    list.sort_by_key(|t| (t.segment(day).map_or(u32::MAX, |s| s.0), t.id));
    list.iter()
        .map(|t| AgendaItem {
            id: t.id as i32,
            name: t.name.as_str().into(),
            when: day_hours(t, day).into(),
            color: task_color(store, t, day, today),
            done: done_on(t, day, today),
        })
        .collect()
}

pub struct Week {
    pub days: Vec<WeekDay>,
    pub bars: Vec<WeekBar>,
    pub more: Vec<WeekMore>,
    pub chips: Vec<WeekChip>,
    pub chip_lines: i32,
    pub hours: Vec<HourLine>,
    pub now_y: f32,
    pub today_column: i32,
    /// Grid height; it may exceed the screen, in which case it scrolls.
    pub grid_height: f32,
    /// Where the grid starts to show: one hour before the first task.
    pub scroll_y: f32,
}

const LABEL: f32 = 16.0;
/// How many tasks fit side by side in a day; the rest go into the "+N".
const LANES: usize = 4;
/// Rows in the band for daily tasks without a time.
const CHIPS: usize = 3;
/// How far a name may rise above the start: the line stretches to reach it.
const DRIFT: f32 = 3.0 * (LABEL + 1.0) + 1.0;
/// Minimum height of an hour in the week, so that four names fit, and in a single day,
/// where each task has a column to itself.
const HOUR: f32 = 4.0 * (LABEL + 1.0) + 4.0;
const DAY_HOUR: f32 = 60.0;
/// Space at the top of each day for the name of a task that starts at 00h00.
const HEAD: f32 = 20.0;

/// Column of each line: the one that starts first goes on the left; among those
/// starting at the same time, the longest and then the most recent.
/// `segments` arrives sorted by start, end and creation.
fn lanes(segments: &[(u32, u32)]) -> Vec<usize> {
    let mut lanes = vec![0; segments.len()];
    let mut ends: Vec<u32> = Vec::new();
    let mut first = 0;
    for group in segments.chunk_by(|x, y| x.0 == y.0) {
        let start = group[0].0;
        let mut who: Vec<usize> = (first..first + group.len()).collect();
        first += group.len();
        who.sort_by_key(|&k| Reverse(segments[k].1));
        let free: Vec<usize> = (0..)
            .filter(|&l| ends.get(l).is_none_or(|&end| end <= start))
            .take(who.len())
            .collect();
        // First choose which ones fit (the oldest); those then swap columns.
        let shown = free.iter().filter(|&&l| l < LANES).count();
        who[..shown].sort_by_key(|&k| Reverse((segments[k].1, k)));
        for (&k, &l) in who.iter().zip(&free) {
            let end = segments[k].1.max(start + 20);
            lanes[k] = l;
            match ends.get_mut(l) {
                Some(e) => *e = end,
                None => ends.push(end),
            }
        }
    }
    lanes
}

/// The free spot for a name closest to `natural`: above, or failing that below.
fn place(natural: f32, busy: &[(f32, f32)], height: f32) -> Option<f32> {
    let hit = |y: f32| busy.iter().find(|o| y < o.1 && y + LABEL > o.0);
    let mut up = natural;
    while let Some(o) = hit(up).filter(|_| up >= 0.0) {
        up = o.0 - LABEL - 1.0;
    }
    if up >= 0.0 && natural - up <= DRIFT {
        return Some(up);
    }
    let mut down = natural;
    while let Some(o) = hit(down) {
        down = o.1 + 1.0;
    }
    (down - natural <= DRIFT && down <= height - LABEL).then_some(down)
}

/// The `span` days (a week, or only one) starting on `first`, from 00h00 to 23h59, in a
/// grid at least `height` pixels tall.
pub fn week(store: &Store, first: NaiveDate, span: u64, height: f32, now: NaiveDateTime) -> Week {
    let today = now.date();
    let single = span == 1;
    let dates: Vec<NaiveDate> = (0..span).map(|i| first + Days::new(i)).collect();
    let days = dates
        .iter()
        .map(|d| WeekDay {
            label: format!("{} {}", weekday(*d), d.day()).into(),
            date: fmt_date(*d).into(),
            today: *d == today,
        })
        .collect();

    // Daily tasks without a time get their own band above the bars.
    let mut chips = Vec::new();
    let mut chip_lines = 0;
    for (i, &d) in dates.iter().enumerate() {
        let list: Vec<&Task> = store
            .tasks
            .iter()
            .filter(|t| t.repeat == Repeat::Anytime && t.occurs_on(d))
            .collect();
        // If they do not fit, the last row is the "+N" (id -1), which opens the day.
        let shown = if list.len() > CHIPS {
            CHIPS - 1
        } else {
            list.len()
        };
        chip_lines = chip_lines.max(list.len().min(CHIPS));
        for (k, t) in list.iter().take(shown).enumerate() {
            chips.push(WeekChip {
                id: t.id as i32,
                day: i as i32,
                line: k as i32,
                name: t.name.as_str().into(),
                color: task_color(store, t, d, today),
            });
        }
        if list.len() > shown {
            chips.push(WeekChip {
                id: -1,
                day: i as i32,
                line: shown as i32,
                name: format!("+{} tasks", list.len() - shown).into(),
                color: Color::default(),
            });
        }
    }

    let per_day: Vec<Vec<(u32, u32, &Task)>> = dates
        .iter()
        .map(|&d| {
            let mut segments: Vec<_> = store
                .tasks
                .iter()
                .filter_map(|t| t.segment(d).map(|(a, b)| (a, b, t)))
                .collect();
            segments.sort_by_key(|s| (s.0, s.1, s.2.id));
            segments
        })
        .collect();
    // A multi-day task that started earlier does not "begin" at midnight.
    let continued =
        |t: &Task, d: NaiveDate| t.repeat == Repeat::Never && t.start.is_some_and(|s| s.date() < d);
    let first_start = dates
        .iter()
        .zip(&per_day)
        .flat_map(|(&d, segments)| segments.iter().filter(move |s| !continued(s.2, d)))
        .map(|s| s.0 / 60)
        .min();
    let minute = now.hour() * 60 + now.minute();
    let hour = if single { DAY_HOUR } else { HOUR };
    let span = (height - HEAD - 6.0).max(hour * 24.0);
    let y_of = |m: u32| HEAD + m as f32 * span / DAY_END as f32;
    // A day opens at the current time; a week, an hour above its first task.
    let from = if single && first == today {
        minute / 60
    } else {
        first_start.unwrap_or(9)
    };
    let scroll_y = y_of(from.saturating_sub(1) * 60) - HEAD;
    let grid_height = span + HEAD + 6.0;
    let height = grid_height;

    let hours = (0..24)
        .map(|h| h * 60)
        .chain([DAY_END - 1])
        .map(|m| HourLine {
            y: y_of(m),
            text: fmt_hm(m).into(),
        })
        .collect();

    let mut bars = Vec::new();
    let mut more = Vec::new();
    for (i, segments) in per_day.iter().enumerate() {
        // Overlapping tasks go side by side.
        let lanes = lanes(&segments.iter().map(|s| (s.0, s.1)).collect::<Vec<_>>());
        // One "+N" for each group of overlapping tasks that does not fit,
        // next to the first one left out.
        let mut groups: Vec<(u32, Option<u32>, i32)> = Vec::new(); // end, start, hidden
        // The group of each task, and how many columns each group takes.
        let mut group = Vec::new();
        let mut wide: Vec<usize> = Vec::new();
        for (&(a, b, _), &lane) in segments.iter().zip(&lanes) {
            let until = b.max(a + 20);
            let hidden = lane >= LANES;
            match groups.last_mut() {
                Some(g) if a < g.0 => {
                    g.0 = g.0.max(until);
                    g.1 = g.1.or(hidden.then_some(a));
                    g.2 += i32::from(hidden);
                }
                _ => {
                    groups.push((until, hidden.then_some(a), i32::from(hidden)));
                    wide.push(0);
                }
            }
            group.push(groups.len() - 1);
            let columns = &mut wide[groups.len() - 1];
            *columns = (*columns).max(lane.min(LANES - 1) + 1);
        }
        // What is already taken (from, to): the "+N" first, then the names.
        let mut placed: Vec<(f32, f32)> = Vec::new();
        for &(_, from, count) in &groups {
            let Some(from) = from else { continue };
            let top = (y_of(from) + 2.0).min(height - LABEL).max(0.0);
            placed.push((top, top + LABEL));
            more.push(WeekMore {
                day: i as i32,
                top,
                count,
            });
        }
        // Lines stretched up to the name, per column.
        let mut stems: Vec<(usize, f32, f32)> = Vec::new();

        let mut visible: Vec<_> = segments
            .iter()
            .zip(&lanes)
            .zip(&group)
            .filter(|((_, l), _)| **l < LANES)
            .collect();
        // Names form a staircase: at the same time, the rightmost one stays next to its line.
        // At midnight they go down from the top, so the leftmost one is placed first.
        visible.sort_by_key(|((s, l), _)| {
            let lane = **l as isize;
            (s.0, if s.0 == 0 { lane } else { -lane })
        });
        for ((&(a, b, t), &lane), &group) in visible {
            let top = y_of(a);
            // The name sits at the top of its line and does not cover the lines to its right;
            // if there is no room nearby, it only avoids the other names.
            // Tasks from earlier days carry their name at the top of the visible area.
            let label = if single {
                Some(top) // the name goes inside the block
            } else if continued(t, dates[i]) {
                let mut y = scroll_y + 2.0;
                while let Some(o) = placed.iter().find(|o| y < o.1 && y + LABEL > o.0) {
                    y = o.1 + 1.0;
                }
                (y <= height - LABEL).then_some(y)
            } else {
                let natural = (top - LABEL - 1.0).min(height - LABEL).max(0.0);
                let mut lines = placed.clone();
                lines.extend(
                    segments
                        .iter()
                        .zip(&lanes)
                        .filter(|(_, l)| **l > lane && **l < LANES)
                        .map(|(s, _)| (y_of(s.0), y_of(s.1).max(y_of(s.0) + 6.0))),
                );
                lines.extend(stems.iter().filter(|s| s.0 > lane).map(|s| (s.1, s.2)));
                place(natural, &lines, height).or_else(|| place(natural, &placed, height))
            };
            // Too far from its line, or no room: not shown (-1).
            let label = label.unwrap_or(-1.0);
            if label >= 0.0 {
                placed.push((label, label + LABEL));
                if label < top {
                    stems.push((lane, label, top));
                }
            }
            bars.push(WeekBar {
                id: t.id as i32,
                day: i as i32,
                lane: lane as i32,
                lanes: wide[group] as i32,
                top,
                height: (y_of(b) - top).max(if single { 20.0 } else { 6.0 }),
                label_top: label,
                sticky: continued(t, dates[i]),
                name: t.name.as_str().into(),
                when: if single {
                    day_hours(t, dates[i]).into()
                } else {
                    SharedString::new()
                },
                color: task_color(store, t, dates[i], today),
            });
        }
    }

    Week {
        days,
        bars,
        more,
        chips,
        chip_lines: chip_lines as i32,
        hours,
        grid_height,
        scroll_y,
        now_y: y_of(minute),
        today_column: dates
            .iter()
            .position(|&d| d == today)
            .map_or(-1, |i| i as i32),
    }
}

pub fn week_title(first: NaiveDate) -> String {
    let last = first + Days::new(6);
    let name = |d: NaiveDate| MONTHS[d.month0() as usize];
    if first.month() == last.month() {
        format!("{} – {} {}", first.day(), last.day(), name(last))
    } else {
        format!(
            "{} {} – {} {}",
            first.day(),
            name(first),
            last.day(),
            name(last)
        )
    }
}

pub fn step_rows(task: &Task, editing: Option<&[usize]>, today: NaiveDate) -> Vec<StepRow> {
    task.step_paths()
        .into_iter()
        .filter_map(|path| {
            let step = task.step(&path)?;
            Some(StepRow {
                path: path_text(&path),
                level: path.len() as i32,
                title: step.title.as_str().into(),
                hours: match step.total() {
                    0 => SharedString::new(),
                    minutes => fmt_minutes(minutes).into(),
                },
                done: task.is_done(&path, today),
                editing: editing == Some(&path[..]),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn cancelled_leaves_the_list_and_waits_at_the_bottom() {
        let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 23).unwrap();
        let mut store = super::Store::default();
        let id = store.upsert(super::Task {
            name: "gave up".into(),
            ..super::Task::default()
        });
        store.task_mut(id).unwrap().toggle_cancelled(day);
        let (rows, n) = super::timeline(
            &store,
            &super::Open::new(),
            &[],
            day.and_hms_opt(12, 0, 0).unwrap(),
        );
        assert!(rows.is_empty() && n == 0);
        let (rows, n) = super::completed(&store, &super::Open::new(), &[], day);
        assert_eq!(
            (rows[0].title.as_str(), rows[1].id, n),
            ("Cancelled", id as i32, 0)
        );
        assert!(!store.task(id).unwrap().occurs_on(day));
    }

    use super::*;

    fn at(day: u32, h: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, day)
            .unwrap()
            .and_hms_opt(h, 0, 0)
            .unwrap()
    }

    fn store() -> Store {
        let mut s = Store::default();
        for (name, tag, end) in [
            ("no deadline", "b", None),
            ("afterwards", "a", Some(at(25, 10))),
            ("overdue", "b", Some(at(21, 10))),
            ("today", "a", Some(at(22, 18))),
        ] {
            s.upsert(Task {
                name: name.into(),
                tags: vec![tag.into()],
                end,
                steps: vec![Step {
                    title: "step".into(),
                    ..Step::default()
                }],
                ..Task::default()
            });
        }
        s
    }

    fn titles(rows: &[Row]) -> Vec<String> {
        rows.iter()
            .filter(|r| r.kind != 2)
            .map(|r| r.title.to_string())
            .collect()
    }

    #[test]
    fn nearest_deadline_first_or_grouped_by_tag() {
        let mut s = store();
        let (rows, count) = timeline(&s, &Open::new(), &[], at(22, 12));
        assert_eq!(count, 4);
        assert_eq!(
            titles(&rows),
            [
                "Overdue",
                "overdue",
                "Today",
                "today",
                "Next 7 days",
                "afterwards",
                "No deadline",
                "no deadline"
            ]
        );
        s.sort_by_tag = true;
        let (rows, _) = timeline(&s, &Open::new(), &[], at(22, 12));
        assert_eq!(
            titles(&rows),
            ["a", "today", "afterwards", "b", "overdue", "no deadline"]
        );
    }

    #[test]
    fn steps_branch_and_groups_alternate() {
        let row = |kind, depth| Row {
            kind,
            depth,
            ..Row::default()
        };
        let overdue = Row {
            late: true,
            ..row(0, 0)
        };
        // Overdue; Today with steps three levels deep; a task on its own.
        let mut rows = vec![
            overdue,
            row(0, 0),
            row(1, 0),
            row(2, 1),
            row(2, 2),
            row(2, 3),
            row(2, 1),
            row(0, 0),
            row(1, 0),
            row(1, 0),
        ];
        layout(&mut rows, true);
        let get = |f: fn(&Row) -> i32| rows.iter().map(f).collect::<Vec<_>>();
        assert_eq!(get(|r| r.prev), [0, 0, 0, 0, 1, 2, 3, 1, 0, 0]);
        assert_eq!(get(|r| r.next), [0, 0, 1, 2, 3, 1, 0, 0, 0, 0]);
        assert_eq!(get(|r| r.deepest), [0, 0, 3, 3, 3, 3, 3, 0, 0, 0]);
        assert_eq!(get(|r| r.light as i32), [1, 0, 0, 0, 0, 0, 0, 1, 1, 1]);
        layout(&mut rows, false);
        assert!(rows.iter().all(|r| !r.light));
    }

    #[test]
    fn everything_starts_folded_and_unfolds_level_by_level() {
        let mut s = store();
        let step = |title: &str, minutes, steps| Step {
            title: title.into(),
            minutes,
            steps,
            ..Step::default()
        };
        s.task_mut(4).unwrap().steps = vec![
            step(
                "study",
                0,
                vec![step("read", 90, vec![]), step("sum up", 30, vec![])],
            ),
            step("practise", 60, vec![]),
        ];
        s.task_mut(4).unwrap().minutes = 300;
        let now = at(22, 12);
        let mut open = Open::new();
        let shown = |s: &Store, open: &Open| -> Vec<(String, String, String, String)> {
            timeline(s, open, &[], now)
                .0
                .iter()
                .filter(|r| r.id == 4)
                .map(|r| [&r.title, &r.progress, &r.hours, &r.whole].map(ToString::to_string))
                .map(|[a, b, c, d]| (a, b, c, d))
                .collect()
        };
        let row = |a: &str, b: &str, c: &str, d: &str| (a.into(), b.into(), c.into(), d.into());
        assert_eq!(shown(&s, &open), [row("today", "0/4", "5h", "")]);
        open.insert((4, vec![]));
        assert_eq!(
            shown(&s, &open)[1..],
            [row("study", "0/2", "2h", ""), row("practise", "", "1h", "")]
        );
        // A completed step stays in its place and takes its time off everything above.
        open.insert((4, vec![0]));
        s.task_mut(4).unwrap().set_done(&[0, 0], true, now.date());
        assert_eq!(
            shown(&s, &open),
            [
                row("today", "1/4", "3h30", "of 5h"),
                row("study", "1/2", "30min", "of 2h"),
                row("read", "", "1h30", ""),
                row("sum up", "", "30min", ""),
                row("practise", "", "1h", ""),
            ]
        );
        assert_eq!(completed(&s, &Open::new(), &[], now.date()).1, 0);
    }

    #[test]
    fn a_completed_task_lingers_and_then_waits_folded() {
        let mut s = store();
        let (now, today) = (at(22, 12), at(22, 12).date());
        s.task_mut(4).unwrap().set_done(&[], true, today);
        let mut open = Open::new();
        assert_eq!(timeline(&s, &open, &[4], now).1, 4);
        assert_eq!(completed(&s, &open, &[4], today).1, 0);
        assert_eq!(timeline(&s, &open, &[], now).1, 3);
        // The heading and the task; unfolded, its steps as well.
        assert_eq!(completed(&s, &open, &[], today).0.len(), 2);
        open.insert((4, vec![]));
        let (rows, count) = completed(&s, &open, &[], today);
        assert_eq!((rows.len(), count), (3, 1));
        assert!(rows[2].done && rows[2].title == "step");
    }

    #[test]
    fn one_day_gives_each_task_its_own_column() {
        let mut s = Store::default();
        for h in [9, 9, 23] {
            s.upsert(Task {
                name: format!("t{h}"),
                start: Some(at(22, h)),
                end: Some(at(22, h) + chrono::Duration::minutes(59)),
                ..Task::default()
            });
        }
        let w = week(&s, at(22, 0).date(), 1, 500.0, at(22, 12));
        assert_eq!((w.days.len(), w.today_column), (1, 0));
        assert!(w.bars.iter().all(|b| b.label_top == b.top));
        // Two at 9h share the width; the one at 23h has it all.
        let shares: Vec<i32> = w.bars.iter().map(|b| b.lanes).collect();
        assert_eq!(shares, [2, 2, 1]);
        assert_eq!(w.bars[2].when, "23h00 – 23h59");
        // The whole day, opening an hour before the current time.
        let hours: Vec<&str> = w.hours.iter().map(|h| h.text.as_str()).collect();
        assert_eq!(
            (hours[0], hours[23], hours[24]),
            ("00h00", "23h00", "23h59")
        );
        assert_eq!(w.scroll_y, 11.0 * DAY_HOUR);
    }

    #[test]
    fn a_crowded_hour_is_capped() {
        let mut s = Store::default();
        for i in 0..30 {
            s.upsert(Task {
                name: format!("t{i}"),
                start: Some(at(22, 10)),
                end: Some(at(22, 11)),
                ..Task::default()
            });
        }
        for i in 0..8 {
            s.upsert(Task {
                name: format!("d{i}"),
                repeat: Repeat::Anytime,
                created: Some(at(22, 0).date()),
                ..Task::default()
            });
        }
        let w = week(&s, monday(at(22, 0).date()), 7, 500.0, at(22, 12));
        assert_eq!(w.bars.len(), LANES);
        assert_eq!(w.more.len(), 1);
        assert_eq!((w.more[0].day, w.more[0].count), (1, 26));
        let tuesday: Vec<_> = w.chips.iter().filter(|c| c.day == 1).collect();
        assert_eq!(tuesday.len(), CHIPS);
        assert_eq!((tuesday[2].id, tuesday[2].name.as_str()), (-1, "+6 tasks"));
        let cells = month_cells(at(22, 0).date(), None, at(22, 0).date(), Some(&s));
        assert!(cells.iter().all(|c| slint::Model::row_count(&c.dots) <= 3));

        // Even on a short screen an hour is tall enough for the four names, as a staircase.
        let low = week(&s, monday(at(22, 0).date()), 7, 90.0, at(22, 12));
        assert!(low.grid_height > HOUR * 24.0);
        for b in &low.bars {
            assert!(b.label_top >= b.top - HOUR && b.label_top < b.top);
        }
        for (i, a) in low.bars.iter().enumerate() {
            assert!(
                low.bars[i + 1..]
                    .iter()
                    .all(|b| (a.label_top - b.label_top).abs() >= LABEL)
            );
        }
        // With no room nearby, the name is not shown.
        assert_eq!(place(100.0, &[(0.0, 400.0)], 400.0), None);
    }

    #[test]
    fn lane_order_follows_start_then_age() {
        // Same time and length: the one created last goes on the left.
        assert_eq!(lanes(&[(600, 660); 4]), [3, 2, 1, 0]);
        // With more than fit, the four oldest stay, in the same order.
        assert_eq!(lanes(&[(600, 660); 6]), [3, 2, 1, 0, 4, 5]);
        // The one that starts first goes on the left, even if it is shorter.
        assert_eq!(lanes(&[(540, 600), (570, 780)]), [0, 1]);
        // Same time: the longer one on the left.
        assert_eq!(lanes(&[(600, 660), (600, 900)]), [1, 0]);
        // A column that became free is reused, without overlaps.
        assert_eq!(lanes(&[(540, 600), (570, 700), (600, 660)]), [0, 1, 0]);
    }

    #[test]
    fn long_activities_are_named_on_every_day() {
        let mut s = Store::default();
        for h in [14, 15] {
            s.upsert(Task {
                name: format!("t{h}"),
                start: Some(at(22, h)),
                end: Some(at(26, h)),
                ..Task::default()
            });
        }
        let w = week(&s, monday(at(22, 0).date()), 7, 500.0, at(22, 12));
        assert_eq!(w.bars.len(), 10);
        assert!(w.bars.iter().all(|b| b.label_top >= 0.0));
    }

    #[test]
    fn week_bars_never_overlap_side_by_side() {
        let mut s = Store::default();
        for h in [9, 9, 14] {
            s.upsert(Task {
                name: format!("t{h}"),
                start: Some(at(22, h)),
                end: Some(at(22, h + 1)),
                ..Task::default()
            });
        }
        let w = week(&s, monday(at(22, 0).date()), 7, 500.0, at(22, 12));
        assert_eq!(w.today_column, 1);
        // Of the two at 9h, the one created last (higher id) goes on the left.
        assert_eq!(w.bars.iter().map(|b| b.lane).collect::<Vec<_>>(), [1, 0, 0]);
        assert!(w.bars[1].id > w.bars[0].id);
        // The two 9h names sit one above the other, without covering each other.
        assert!((w.bars[0].label_top - w.bars[1].label_top).abs() >= LABEL);
    }
}
