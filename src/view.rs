//! From the model to the rows, cells and bars that the interface shows.

use crate::model::*;
use crate::ui::{
    AgendaItem, DayCell, DayMark, HourLine, Row, StepLine, StepRow, Tone, WeekBar, WeekChip,
    WeekDay, WeekMore,
};
use chrono::{Datelike, Days, Months, NaiveDate, NaiveDateTime, Timelike};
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

/// "5 January"; with the year when the day is far away.
fn long_date(d: NaiveDate, today: NaiveDate) -> String {
    let month = MONTHS[d.month0() as usize];
    if (d - today).num_days().abs() < 300 {
        format!("{} {month}", d.day())
    } else {
        format!("{} {month} {}", d.day(), d.year())
    }
}

/// "4 – 18 January", "28 December – 3 January" or, with `short` names, "28 Dec – 3 Jan".
fn span(first: NaiveDate, last: NaiveDate, short: bool) -> String {
    let name = |d: NaiveDate| {
        let name = MONTHS[d.month0() as usize];
        if short { &name[..3] } else { name }
    };
    if (first.year(), first.month()) == (last.year(), last.month()) {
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

pub fn day_name(d: NaiveDate, today: NaiveDate) -> String {
    match (d - today).num_days() {
        -1 => "Yesterday".into(),
        0 => "Today".into(),
        1 => "Tomorrow".into(),
        2..=6 => d.format("%A").to_string(),
        _ => long_date(d, today),
    }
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

/// "Today 14h00 – 15h00". The day is left out when it is `known`: that of the heading above.
pub fn when(t: &Task, now: NaiveDateTime, known: Option<NaiveDate>) -> Option<String> {
    let today = now.date();
    let at = |d: NaiveDateTime| {
        if known == Some(d.date()) {
            fmt_time(d.time())
        } else {
            format!("{} {}", day_name(d.date(), today), fmt_time(d.time()))
        }
    };
    match t.repeat {
        Repeat::At(time) => {
            let day = t.deadline(now).map_or(today, |d| d.date());
            let until = t.until.map(|u| format!(" – {}", fmt_time(u)));
            Some(at(day.and_time(time)) + &until.unwrap_or_default())
        }
        Repeat::Anytime => {
            let day = t.deadline(now)?.date();
            (known != Some(day)).then(|| day_name(day, today))
        }
        Repeat::Never => match (t.start, t.end) {
            (Some(s), Some(e)) if s.date() == e.date() => {
                Some(format!("{} – {}", at(s), fmt_time(e.time())))
            }
            (Some(s), Some(e)) => Some(format!("{} → {}", at(s), at(e))),
            (one, None) | (None, one) => one.map(at),
        },
    }
}

/// "Today 14h00 – 15h00 · daily · home".
fn meta(t: &Task, now: NaiveDateTime, known: Option<NaiveDate>) -> String {
    let mut parts: Vec<String> = when(t, now, known).into_iter().collect();
    match (t.repeat, t.start, t.end) {
        (Repeat::Never, None, Some(end)) => {
            // "due yesterday 17h00", but "due Thursday 17h00".
            let near = (end.date() - now.date()).num_days().abs() <= 1;
            for p in &mut parts {
                *p = format!("due {}", if near { p.to_lowercase() } else { p.clone() });
            }
        }
        (Repeat::Never, ..) => {}
        (Repeat::At(_), ..) => parts.push(rhythm(t)),
        (Repeat::Anytime, ..) => {
            // Apart from daily tasks, the next date is what matters.
            if t.every == Every::Day && t.interval <= 1 {
                parts.clear();
            }
            parts.push(format!("{}, any time", rhythm(t)));
        }
    }
    if !t.tags.is_empty() {
        parts.push(t.tags.join(", "));
    }
    parts.join(" · ")
}

/// When a task is due, for its heading: the name of the period, its dates and, if it is one
/// day, that day.
fn period(
    deadline: Option<NaiveDateTime>,
    now: NaiveDateTime,
) -> (&'static str, String, Option<NaiveDate>) {
    let today = now.date();
    let Some(due) = deadline else {
        return ("No deadline", String::new(), None);
    };
    if due < now {
        return ("Overdue", String::new(), None);
    }
    let day = |n| today + Days::new(n);
    // The last day of next month.
    let last = first_of_month(today) + Months::new(2) - Days::new(1);
    match (due.date() - today).num_days() {
        0 => ("Today", long_date(today, today), Some(today)),
        1 => ("Tomorrow", long_date(day(1), today), Some(day(1))),
        2..=6 => (
            "Next 7 days",
            format!("until {}", long_date(day(6), today)),
            None,
        ),
        7..=21 => ("Next 3 weeks", span(day(7), day(21), false), None),
        _ if due.date() <= last => ("Next month", span(day(22), last, false), None),
        _ => (
            "Later",
            format!("from {}", long_date(last + Days::new(1), today)),
            None,
        ),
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

/// How many steps below a node are done: "2 of 8", and as a fraction.
fn progress(t: &Task, path: &[usize], today: NaiveDate) -> (SharedString, f32) {
    match t.progress(path, today) {
        (_, 0) => Default::default(),
        (done, total) => (
            format!("{done} of {total}").into(),
            done as f32 / total as f32,
        ),
    }
}

fn tone(store: &Store, t: &Task, late: bool) -> Tone {
    Tone {
        color: task_color(store, t),
        late,
    }
}

fn header(title: &str, dates: String) -> Row {
    Row {
        heading: true,
        title: title.into(),
        meta: dates.into(),
        tone: Tone {
            late: title == "Overdue",
            ..Tone::default()
        },
        ..Row::default()
    }
}

/// The row of a task, with the steps that are unfolded. With `whole`, unfolding the task
/// shows every step at once.
fn row(t: &Task, tone: Tone, open: &Open, today: NaiveDate, whole: bool) -> Row {
    let (hours, total) = hours(t, &[], today);
    let (progress, part) = progress(t, &[], today);
    let mut steps = Vec::new();
    let collapsed = !open.contains(&(t.id, Path::new()));
    if !collapsed {
        unfold(&mut steps, t, &mut Path::new(), open, today, whole);
        for i in 1..steps.len() {
            steps[i - 1].next = steps[i].depth;
            steps[i].prev = steps[i - 1].depth;
        }
    }
    Row {
        id: t.id as i32,
        title: t.name.as_str().into(),
        tone,
        done: t.is_done(&[], today),
        hours,
        whole: total,
        progress,
        part,
        collapsed,
        steps: model(steps),
        ..Row::default()
    }
}

/// The steps below the node at `path`, and those below each one that is unfolded.
fn unfold(
    lines: &mut Vec<StepLine>,
    t: &Task,
    path: &mut Path,
    open: &Open,
    today: NaiveDate,
    whole: bool,
) {
    let steps = t.step(path).map_or(&t.steps, |s| &s.steps);
    for (i, step) in steps.iter().enumerate() {
        path.push(i);
        let shown = whole || open.contains(&(t.id, path.clone()));
        let (progress, part) = if whole {
            Default::default()
        } else {
            progress(t, path, today)
        };
        lines.push(StepLine {
            path: path_text(path),
            title: step.title.as_str().into(),
            done: t.is_done(path, today),
            hours: hours(t, path, today).0,
            progress,
            part,
            collapsed: !shown,
            depth: path.len() as i32,
            ..StepLine::default()
        });
        if shown {
            unfold(lines, t, path, open, today, whole);
        }
        path.pop();
    }
}

/// The colours that the line meets above and below each row.
fn thread(rows: &mut [Row]) {
    for i in 0..rows.len() {
        rows[i].below = rows[i].tone.clone();
        if let Some(next) = rows.get(i + 1)
            && (rows[i].heading || !next.heading)
        {
            rows[i].below = next.tone.clone();
        }
        if rows[i].heading && i > 0 {
            rows[i].above = rows[i - 1].tone.clone();
        }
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
        let (title, dates, known) = if store.sort_by_tag {
            (t.primary_tag(), String::new(), None)
        } else {
            period(deadline, now)
        };
        if title != group {
            group = title.to_string();
            rows.push(header(title, dates));
        }
        let tone = tone(store, t, deadline.is_some_and(|d| d < now));
        rows.push(Row {
            meta: meta(t, now, known).into(),
            desc: t.desc.lines().next().unwrap_or_default().into(),
            ..row(t, tone, open, today, false)
        });
    }
    thread(&mut rows);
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
    let ended = |word: &str, day: NaiveDate, t: &Task| {
        let mut parts = vec![format!("{word} on {}", long_date(day, today))];
        parts.extend(t.tags.iter().cloned());
        SharedString::from(parts.join(" · "))
    };
    for t in &list {
        let tag = t.primary_tag();
        if group != Some(tag) {
            group = Some(tag);
            rows.push(header(tag, String::new()));
        }
        rows.push(Row {
            meta: t.done.map(|d| ended("completed", d, t)).unwrap_or_default(),
            ..row(t, tone(store, t, false), open, today, true)
        });
    }
    // At the end, newest first: the circle resumes the task.
    let mut dropped: Vec<(&Task, NaiveDate)> = store
        .tasks
        .iter()
        .filter_map(|t| t.cancelled.map(|day| (t, day)))
        .collect();
    dropped.sort_by_key(|&(t, day)| (Reverse(day), t.id));
    if !dropped.is_empty() {
        rows.push(header("Cancelled", String::new()));
    }
    for (t, day) in dropped {
        rows.push(Row {
            id: t.id as i32,
            title: t.name.as_str().into(),
            meta: ended("cancelled", day, t),
            tone: tone(store, t, false),
            done: true,
            ..Row::default()
        });
    }
    thread(&mut rows);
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

fn task_color(store: &Store, t: &Task) -> Color {
    rgb(store.color_of(t.primary_tag()))
}

pub fn month_title(month: NaiveDate) -> String {
    format!("{} {}", MONTHS[month.month0() as usize], month.year())
}

/// The 6 weeks of a month. With `store`, each day gets its tasks.
pub fn month_cells(
    month: NaiveDate,
    picked: Option<NaiveDate>,
    now: NaiveDateTime,
    store: Option<&Store>,
) -> Vec<DayCell> {
    // What the largest cell has room for; the rest is only counted.
    const NAMES: usize = 6;
    let today = now.date();
    let first = monday(first_of_month(month));
    let mark = |store: &Store, t: &Task| {
        let late = !t.repeats() && t.done.is_none() && t.deadline(now).is_some_and(|d| d < now);
        tone(store, t, late)
    };
    (0..42)
        .map(|i| {
            let day = first + Days::new(i);
            let tasks = store.into_iter().flat_map(|s| s.tasks.iter());
            let (mut free, mut named): (Vec<&Task>, Vec<&Task>) = tasks
                .filter(|t| t.occurs_on(day))
                .partition(|t| t.repeat == Repeat::Anytime);
            named.sort_by_key(|t| (t.segment(day).map_or(u32::MAX, |s| s.0), t.id));
            let total = free.len() + named.len();
            named.truncate(NAMES);
            free.truncate(NAMES);
            DayCell {
                day: day.day().to_string().into(),
                date: fmt_date(day).into(),
                inside: day.month() == month.month(),
                today: day == today,
                picked: Some(day) == picked,
                total: total as i32,
                marks: model(store.map_or_else(Vec::new, |s| {
                    named
                        .iter()
                        .map(|t| DayMark {
                            name: t.name.as_str().into(),
                            tone: mark(s, t),
                        })
                        .collect()
                })),
                free: model(
                    store.map_or_else(Vec::new, |s| free.iter().map(|t| mark(s, t)).collect()),
                ),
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
            color: task_color(store, t),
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

/// How many tasks fit side by side in a day; the rest go into the "+N".
const LANES: usize = 4;
/// Rows in the band for daily tasks without a time.
const CHIPS: usize = 3;
/// Height of an hour, and of the space above 00h00, so that its label is not cut.
const HOUR: f32 = 56.0;
const HEAD: f32 = 10.0;
/// Height of the shortest block: its name fits.
const BLOCK: f32 = 24.0;
/// Height of a "+N".
const MORE: f32 = 18.0;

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
                color: task_color(store, t),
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
    let span = (height - HEAD - 6.0).max(HOUR * 24.0);
    let y_of = |m: u32| HEAD + m as f32 * span / DAY_END as f32;
    // A day opens at the current time; a week, an hour above its first task.
    let from = if single && first == today {
        minute / 60
    } else {
        first_start.unwrap_or(9)
    };
    let scroll_y = y_of(from.saturating_sub(1) * 60) - HEAD;
    let grid_height = span + HEAD + 6.0;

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
        for &(_, from, count) in &groups {
            let Some(from) = from else { continue };
            more.push(WeekMore {
                day: i as i32,
                // On the upper edge of the last one, where it hides the least.
                top: (y_of(from) - MORE / 2.0).clamp(0.0, grid_height - MORE),
                count,
            });
        }
        let shown = segments.iter().zip(&lanes).zip(&group);
        for ((&(a, b, t), &lane), &group) in shown.filter(|((_, l), _)| **l < LANES) {
            let top = y_of(a);
            let mut when = vec![day_hours(t, dates[i])];
            if single {
                when.extend(t.tags.iter().cloned());
                if let (done, total @ 1..) = t.progress(&[], today) {
                    when.push(format!("{done} of {total} steps"));
                }
            }
            bars.push(WeekBar {
                id: t.id as i32,
                day: i as i32,
                lane: lane as i32,
                lanes: wide[group] as i32,
                top,
                height: (y_of(b) - top).max(BLOCK),
                sticky: continued(t, dates[i]),
                name: t.name.as_str().into(),
                when: when.join(" · ").into(),
                color: task_color(store, t),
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

pub fn week_title(first: NaiveDate, short: bool) -> String {
    span(first, first + Days::new(6), short)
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
        rows.iter().map(|r| r.title.to_string()).collect()
    }

    /// The unfolded steps of a row.
    fn steps(row: &Row) -> Vec<StepLine> {
        slint::Model::iter(&row.steps).collect()
    }

    #[test]
    fn each_period_says_which_days_it_covers() {
        let now = at(28, 12);
        let after = |days| period(Some(now + chrono::Duration::days(days)), now);
        let text = |days| {
            let (name, dates, _) = after(days);
            format!("{name}: {dates}")
        };
        assert_eq!(text(-1), "Overdue: ");
        assert_eq!(text(0), "Today: 28 December");
        assert_eq!(text(1), "Tomorrow: 29 December");
        assert_eq!(text(2), "Next 7 days: until 3 January");
        assert_eq!(text(6), text(2));
        assert_eq!(text(7), "Next 3 weeks: 4 – 18 January");
        assert_eq!(text(21), text(7));
        assert_eq!(text(22), "Next month: 19 – 31 January");
        assert_eq!(text(34), text(22));
        assert_eq!(text(35), "Later: from 1 February");
        assert_eq!(period(None, now).0, "No deadline");
        // The heading already says the day; the other periods need it beside the task.
        assert_eq!(after(1).2, Some(at(29, 0).date()));
        assert_eq!(after(2).2, None);
        let mut t = Task {
            start: Some(at(29, 15)),
            end: Some(at(29, 16)),
            ..Task::default()
        };
        assert_eq!(meta(&t, now, None), "Tomorrow 15h00 – 16h00");
        assert_eq!(meta(&t, now, after(1).2), "15h00 – 16h00");
        (t.start, t.end) = (None, Some(at(27, 17)));
        assert_eq!(meta(&t, now, None), "due yesterday 17h00");
        t.end = Some(at(31, 17));
        assert_eq!(meta(&t, now, None), "due Thursday 17h00");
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
    fn steps_branch_and_the_line_takes_the_colours() {
        let mut s = store();
        for (tag, color) in [("a", 0x112233), ("b", 0x445566)] {
            s.tag_colors.insert(tag.into(), color);
        }
        let step = |steps| Step {
            steps,
            ..Step::default()
        };
        // Three levels down and back to the first one.
        s.task_mut(4).unwrap().steps = vec![step(vec![step(vec![step(vec![])])]), step(vec![])];
        let open = [vec![], vec![0], vec![0, 0]].map(|p| (4, p)).into();
        let (rows, _) = timeline(&s, &open, &[], at(22, 12));
        let lines = steps(&rows[3]);
        let get = |f: fn(&StepLine) -> i32| lines.iter().map(f).collect::<Vec<_>>();
        assert_eq!(get(|l| l.depth), [1, 2, 3, 1]);
        assert_eq!(get(|l| l.prev), [0, 1, 2, 3]);
        assert_eq!(get(|l| l.next), [2, 3, 1, 0]);

        // Overdue (b), its heading, "Today" and its task (a): the colours meet at the headings.
        assert!(rows[0].tone.late && rows[0].below.late && rows[1].tone.late);
        assert!(rows[2].above.late && !rows[2].below.late);
        assert_eq!(rows[2].below.color, rgb(0x112233));
        assert_eq!(rows[3].below.color, rgb(0x112233)); // a heading follows
        // Two tasks of the same heading: the line already changes between them.
        s.sort_by_tag = true;
        s.tag_colors.insert("c".into(), 0x778899);
        s.task_mut(1).unwrap().tags = vec!["b".into(), "c".into()];
        let (rows, _) = timeline(&s, &Open::new(), &[], at(22, 12));
        assert!(rows[4].tone.late && !rows[4].below.late);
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
            let rows = timeline(s, open, &[], now).0;
            let task = rows.iter().find(|r| r.id == 4).unwrap();
            let own = [&task.title, &task.progress, &task.hours, &task.whole];
            let mut out = vec![own.map(ToString::to_string)];
            out.extend(
                steps(task)
                    .iter()
                    .map(|l| [&l.title, &l.progress, &l.hours].map(ToString::to_string))
                    .map(|[a, b, c]| [a, b, c, String::new()]),
            );
            out.into_iter().map(|[a, b, c, d]| (a, b, c, d)).collect()
        };
        let row = |a: &str, b: &str, c: &str, d: &str| (a.into(), b.into(), c.into(), d.into());
        assert_eq!(shown(&s, &open), [row("today", "0 of 4", "5h", "")]);
        open.insert((4, vec![]));
        assert_eq!(
            shown(&s, &open)[1..],
            [
                row("study", "0 of 2", "2h", ""),
                row("practise", "", "1h", "")
            ]
        );
        // A completed step stays in its place and takes its time off everything above.
        open.insert((4, vec![0]));
        s.task_mut(4).unwrap().set_done(&[0, 0], true, now.date());
        assert_eq!(
            shown(&s, &open),
            [
                row("today", "1 of 4", "3h30", "of 5h"),
                row("study", "1 of 2", "30min", ""),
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
        assert_eq!((rows.len(), count), (2, 1));
        let steps = steps(&rows[1]);
        assert!(steps.len() == 1 && steps[0].done && steps[0].title == "step");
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
        assert_eq!(w.scroll_y, 11.0 * HOUR);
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
        // The month counts them all, and only sends as many as a cell can show.
        let cells = month_cells(at(22, 0).date(), None, at(22, 0), Some(&s));
        let day = cells.iter().find(|c| c.today).unwrap();
        use slint::Model as _;
        let shown = (day.marks.row_count(), day.free.row_count());
        assert_eq!((day.total, shown), (38, (6, 6)));
        // On a short screen the hours keep their height, and the grid scrolls.
        let low = week(&s, monday(at(22, 0).date()), 7, 90.0, at(22, 12));
        assert!(low.grid_height > HOUR * 24.0);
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
        // From the second day on, the name follows the top of what is in view.
        assert_eq!(w.bars.iter().filter(|b| b.sticky).count(), 8);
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
        assert_eq!(
            w.bars.iter().map(|b| b.lanes).collect::<Vec<_>>(),
            [2, 2, 1]
        );
    }
}
