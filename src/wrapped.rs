//! Puts the figures from `stats` into words for the "Wrapped" tab.

use crate::model::{Store, fmt_minutes};
use crate::stats::{self, Work, Year};
use crate::ui::{Column, Fact, MainWindow, Meter, Ranking, Share, Stats};
use crate::view::{self, MONTHS};
use crate::{filter, glass};
use chrono::{Datelike, NaiveDateTime};
use slint::{Color, ComponentHandle, Image, Model, ModelRc, SharedPixelBuffer};
use std::collections::BTreeSet;

const DAYS: [(&str, &str); 7] = [
    ("Mon", "Monday"),
    ("Tue", "Tuesday"),
    ("Wed", "Wednesday"),
    ("Thu", "Thursday"),
    ("Fri", "Friday"),
    ("Sat", "Saturday"),
    ("Sun", "Sunday"),
];
/// Tags and routines in view; the other tags go into "Others".
const TOP: usize = 5;
/// Tags beside the chosen month; they take the height of the list of months.
const MONTH_TAGS: usize = 7;

/// "1 task", "3 tasks".
fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn ratio(part: usize, whole: usize) -> f32 {
    part as f32 / whole.max(1) as f32
}

fn percent(part: usize, whole: usize) -> usize {
    (part * 100 + whole / 2) / whole.max(1)
}

/// The "title" of the year and the sentence that explains it.
fn persona(y: &Year) -> (&'static str, String) {
    let total: usize = y.states.iter().sum();
    let [_, _, _, overdue, cancelled] = y.states;
    let hits: usize = y.routines.iter().map(|r| r.done).sum();
    let tries = hits + y.routines.iter().map(|r| r.missed).sum::<usize>();
    let finished = y.on_time + y.done_late;
    if total == 0 {
        (
            "Still warming up",
            "Create some tasks and your year will begin to take shape.".into(),
        )
    } else if tries >= 10 && hits * 5 >= tries * 4 {
        let p = percent(hits, tries);
        (
            "Creature of habit",
            format!("You completed a routine {p}% of the times it was due."),
        )
    } else if finished >= 5 && y.on_time * 5 >= finished * 4 {
        let p = percent(y.on_time, finished);
        (
            "Swiss timepiece",
            format!("{p}% of what you completed was on time."),
        )
    } else if y.done_late + overdue > y.on_time {
        (
            "Master of postponement",
            format!(
                "{} the deadline. Tomorrow, without fail.",
                count(y.done_late + overdue, "task missed", "tasks missed")
            ),
        )
    } else if cancelled * 4 > total {
        (
            "A change of heart",
            format!(
                "{}. Knowing when to let go is also planning.",
                count(cancelled, "cancelled task", "cancelled tasks")
            ),
        )
    } else {
        (
            "Industrious ant",
            "One task at a time, and the year gets done.".into(),
        )
    }
}

fn ring(y: &Year) -> Vec<Share> {
    let percents = stats::percents(&y.states);
    (0..y.states.len())
        .map(|i| Share {
            label: stats::STATES[i].into(),
            value: y.states[i].to_string().into(),
            percent: format!("{}%", percents[i]).into(),
            part: y.states[i] as f32,
            x: -1.0,
            y: -1.0,
            ..Share::default()
        })
        .collect()
}

/// How much of the wheel of months is the hole. It must match `wrapped.slint`.
const HOLE: f32 = 0.4;

fn hours(tag: &stats::Tag) -> String {
    let mut text = count(tag.tasks, "task", "tasks");
    if tag.spent > 0 {
        text += &format!(" · {} spent", fmt_minutes(tag.spent));
    }
    if tag.left > 0 {
        text += &format!(" · {} remaining", fmt_minutes(tag.left));
    }
    text
}

fn tags(y: &Year, store: &Store) -> Vec<Meter> {
    let most = y.tags.first().map_or(1, |t| t.tasks);
    let mut out: Vec<Meter> = y
        .tags
        .iter()
        .take(TOP)
        .map(|t| Meter {
            name: t.name.as_str().into(),
            detail: hours(t).into(),
            value: ratio(t.tasks, most),
            color: view::rgb(store.color_of(&t.name)),
            ..Meter::default()
        })
        .collect();
    if y.tags.len() > TOP {
        let rest = y.tags[TOP..]
            .iter()
            .fold(stats::Tag::default(), |mut sum, t| {
                sum.tasks += t.tasks;
                sum.spent += t.spent;
                sum.left += t.left;
                sum
            });
        out.push(Meter {
            name: format!("Others ({})", y.tags.len() - TOP).into(),
            detail: hours(&rest).into(),
            value: ratio(rest.tasks, most).min(1.0),
            ..Meter::default()
        });
    }
    out
}

fn days(y: &Year) -> (Vec<Column>, String) {
    // With the same number of tasks, the time breaks the tie.
    let weight = |i: usize| (y.weekdays[i].tasks, y.weekdays[i].minutes);
    let busiest = (0..7).rev().max_by_key(|&i| weight(i)).unwrap_or(0);
    let freest = (0..7).min_by_key(|&i| weight(i)).unwrap_or(0);
    let most = y.weekdays[busiest].tasks;
    let columns = (0..7)
        .map(|i| Column {
            label: DAYS[i].0.into(),
            value: y.weekdays[i].tasks.to_string().into(),
            height: ratio(y.weekdays[i].tasks, most),
            best: most > 0 && i == busiest,
        })
        .collect();
    let day = |i: usize| {
        let load = y.weekdays[i];
        let mut text = format!("{} ({}", DAYS[i].1, count(load.tasks, "task", "tasks"));
        if load.minutes > 0 {
            text += &format!(", {}", fmt_minutes(load.minutes));
        }
        text + ")"
    };
    let note = if most == 0 {
        "There are no dated tasks in this year.".into()
    } else {
        format!("Busiest: {}. Freest: {}.", day(busiest), day(freest))
    };
    (columns, note)
}

/// "3 tasks · 5 steps".
fn amount(w: &Work) -> String {
    let mut text = count(w.tasks, "task", "tasks");
    if w.steps > 0 {
        text += &format!(" · {}", count(w.steps, "step", "steps"));
    }
    text
}

fn time(minutes: u32) -> String {
    match minutes {
        0 => "0h".into(),
        _ => fmt_minutes(minutes),
    }
}

/// Created, Done and Overdue are measured by the number of tasks and steps; "Time spent"
/// is the time of what was done.
fn measure(metric: i32) -> usize {
    [
        stats::CREATED,
        stats::COMPLETED,
        stats::OVERDUE,
        stats::COMPLETED,
    ][metric.clamp(0, 3) as usize]
}

/// The months, and what the wheel says in its centre about the chosen one.
fn months(y: &Year, metric: i32, chosen: usize) -> (Vec<Share>, String) {
    let work = y.months.each_ref().map(|m| m.work[measure(metric)]);
    let values = work.map(|w| match metric {
        3 => w.minutes as usize,
        _ => w.tasks + w.steps,
    });
    let percents = stats::percents(&values);
    let parts = values.map(|v| v as f32);
    let shares = glass::centres(&parts, HOLE, Some(chosen))
        .into_iter()
        .enumerate()
        .map(|(i, (x, y))| {
            // Only the large slices have room for the name; the list has all of them.
            let fits = percents[i] >= 5;
            Share {
                label: MONTHS[i].chars().take(3).collect::<String>().into(),
                value: amount(&work[i]).into(),
                tasks: work[i].tasks.to_string().into(),
                steps: work[i].steps.to_string().into(),
                hours: time(work[i].minutes).into(),
                percent: format!("{}%", percents[i]).into(),
                part: parts[i],
                x: if fits { x } else { -1.0 },
                y: if fits { y } else { -1.0 },
            }
        })
        .collect();
    let count = match metric {
        3 => time(work[chosen].minutes),
        _ => values[chosen].to_string(),
    };
    (shares, count)
}

/// Draws a wheel. The colours follow the slices; those with nothing are skipped.
fn wheel(
    shares: &ModelRc<Share>,
    colors: &ModelRc<Color>,
    side: i32,
    hole: f32,
    pop: i32,
) -> Image {
    let side = side.clamp(1, 2000) as u32;
    let parts: Vec<_> = shares
        .iter()
        .zip(colors.iter())
        .map(|(s, c)| (s.part, [c.red(), c.green(), c.blue()]))
        .collect();
    let pixels = glass::wheel(side as usize, &parts, hole, usize::try_from(pop).ok());
    Image::from_rgba8_premultiplied(SharedPixelBuffer::clone_from_slice(&pixels, side, side))
}

pub fn draw_wheels(ui: &MainWindow) {
    ui.global::<Stats>()
        .on_wheel(|shares, colors, side, hole, pop| wheel(&shares, &colors, side, hole, pop));
}

/// The tags of a month, the one that takes the most time first.
fn month_tags(y: &Year, store: &Store, metric: i32, month: usize) -> Vec<Meter> {
    let mut list: Vec<(String, Work)> = y.months[month].tags[measure(metric)]
        .iter()
        .map(|(name, work)| (name.clone(), *work))
        .collect();
    list.sort_by_key(|(_, w)| std::cmp::Reverse((w.minutes, w.tasks + w.steps)));
    if list.len() > MONTH_TAGS {
        let rest = list.split_off(MONTH_TAGS - 1);
        let mut sum = Work::default();
        rest.iter().for_each(|(_, w)| sum.add(*w));
        list.push((format!("Others ({})", rest.len()), sum));
    }
    let most = list.iter().map(|(_, w)| w.minutes).max().unwrap_or(0);
    list.into_iter()
        .map(|(name, w)| Meter {
            color: if name.starts_with("Others (") {
                Color::default()
            } else {
                view::rgb(store.color_of(&name))
            },
            name: name.into(),
            detail: amount(&w).into(),
            hours: time(w.minutes).into(),
            value: ratio(w.minutes as usize, most as usize),
            ..Meter::default()
        })
        .collect()
}

/// The first five of a list of (name, weight, text), heaviest first. What weighs nothing is
/// left out.
fn ranking(title: &str, items: impl Iterator<Item = (&'static str, usize, String)>) -> Ranking {
    let mut items: Vec<_> = items.filter(|i| i.1 > 0).collect();
    items.sort_by_key(|i| std::cmp::Reverse(i.1));
    let most = items.first().map_or(1, |i| i.1);
    let items = items
        .into_iter()
        .take(TOP)
        .map(|(name, weight, text)| Meter {
            name: name.into(),
            detail: text.into(),
            value: ratio(weight, most),
            ..Meter::default()
        });
    Ranking {
        title: title.into(),
        items: view::model(items.collect()),
    }
}

/// What the other cards do not show: "Days of the week" already has the days with the most
/// and the least scheduled, and "Month by month" what was completed in each month.
fn rankings(y: &Year) -> Vec<Ranking> {
    let months = || MONTHS.into_iter().zip(&y.months);
    let scheduled = |load: stats::Load| match load.tasks {
        0 => "nothing scheduled".to_string(),
        n => format!("{} · {}", count(n, "task", "tasks"), time(load.minutes)),
    };
    // Time first; between equal times, the number of tasks.
    let weight = |load: stats::Load| ((load.minutes as usize) << 16) + load.tasks.min(0xffff);
    let heaviest = y.months.iter().map(|m| weight(m.load)).max().unwrap_or(0);
    let tasks = |n: usize| count(n, "task", "tasks");
    let days = |n: &[usize; 7], one, many| {
        let n = *n;
        (0..7).map(move |i| (DAYS[i].1, n[i], count(n[i], one, many)))
    };
    let all = [
        ranking(
            "Busiest months",
            months().map(|(name, m)| (name, weight(m.load), scheduled(m.load))),
        ),
        // The lighter, the higher: nothing at all weighs the most.
        ranking(
            "Freest months",
            months()
                .filter(|_| heaviest > 0)
                .map(|(name, m)| (name, heaviest + 1 - weight(m.load), scheduled(m.load))),
        ),
        ranking(
            "Late finishes, by month",
            months().map(|(name, m)| (name, m.late, tasks(m.late))),
        ),
        ranking(
            "Left undone, by month",
            months().map(|(name, m)| (name, m.missed, tasks(m.missed))),
        ),
        ranking(
            "Completed, by weekday",
            days(&y.finished, "thing done", "things done"),
        ),
        ranking("Delays, by weekday", days(&y.delayed, "delay", "delays")),
    ];
    all.into_iter().collect()
}

fn fact(label: &str, value: impl Into<String>, detail: impl Into<String>) -> Fact {
    Fact {
        label: label.into(),
        value: value.into().into(),
        detail: detail.into().into(),
    }
}

/// The champions and the list of routines.
fn routines(y: &Year) -> (Vec<Fact>, Vec<Meter>) {
    let mut highlights = Vec::new();
    let top = |by: fn(&stats::Routine) -> usize| {
        y.routines
            .iter()
            .rev()
            .max_by_key(|r| by(r))
            .filter(|r| by(r) > 0)
    };
    if let Some(r) = top(|r| r.done) {
        let n = count(r.done, "time", "times");
        highlights.push(fact("Most completed", r.name.clone(), n));
    }
    if let Some(r) = top(|r| r.missed) {
        let n = count(r.missed, "miss", "misses");
        highlights.push(fact("Most missed", r.name.clone(), n));
    }
    if let Some(r) = top(|r| r.spent as usize) {
        highlights.push(fact(
            "Most time-consuming",
            r.name.clone(),
            fmt_minutes(r.spent),
        ));
    }
    let mut list: Vec<&stats::Routine> = y.routines.iter().collect();
    list.sort_by_key(|r| std::cmp::Reverse(r.done + r.missed));
    let meters = list
        .into_iter()
        .take(TOP)
        .map(|r| {
            let tries = r.done + r.missed;
            let mut detail = format!(
                "{} · {} · best streak {}",
                count(r.done, "done", "done"),
                count(r.missed, "missed", "missed"),
                r.best
            );
            if r.spent > 0 {
                detail += &format!(" · {}", fmt_minutes(r.spent));
            }
            Meter {
                name: r.name.as_str().into(),
                detail: detail.into(),
                value: ratio(r.done, tries),
                extra: ratio(r.missed, tries),
                ..Meter::default()
            }
        })
        .collect();
    (highlights, meters)
}

pub fn facts(y: &Year) -> Vec<Fact> {
    let mut out = Vec::new();
    if let Some((day, n)) = y.best_day
        && n > 1
    {
        let month = MONTHS[day.month0() as usize];
        let when = format!("{} {month}", day.day());
        out.push(fact("Record day", format!("{n} done"), when));
    }
    if y.streak > 1 {
        let value = format!("{} days", y.streak);
        out.push(fact("Longest streak", value, "with something done"));
    }
    let finished = y.on_time + y.done_late;
    if finished > 0 {
        let value = format!("{}%", percent(y.on_time, finished));
        let detail = format!("{} of {finished} completed", y.on_time);
        out.push(fact("On time", value, detail));
    }
    if y.spent > 0 {
        let films = y.spent as usize / 120;
        let detail = if films > 0 {
            format!("as long as {}", count(films, "film", "films"))
        } else {
            "well spent".into()
        };
        out.push(fact("Time invested", fmt_minutes(y.spent), detail));
    }
    let done = y.months.each_ref().map(|m| {
        let work = m.work[stats::COMPLETED];
        work.tasks + work.steps
    });
    if let Some(m) = (0..12).rev().max_by_key(|&i| done[i])
        && done[m] > 0
    {
        let detail = count(done[m], "thing done", "things done");
        out.push(fact("Best month", MONTHS[m], detail));
    }
    if let Some((name, days)) = &y.worst_delay {
        let value = count(*days as usize, "day", "days");
        out.push(fact("Longest delay", value, name.clone()));
    }
    if let Some((name, days)) = &y.oldest {
        let value = count(*days as usize, "day", "days");
        out.push(fact("Waiting the longest", value, name.clone()));
    }
    if let Some((name, steps)) = &y.pickiest {
        let value = format!("{steps} steps");
        out.push(fact("Most detailed", value, name.clone()));
    }
    if y.timed >= 5 {
        if y.morning * 5 >= y.timed * 3 {
            let value = format!("{}%", percent(y.morning, y.timed));
            out.push(fact("Early bird", value, "before noon"));
        } else if y.evening * 5 >= y.timed * 2 {
            let value = format!("{}%", percent(y.evening, y.timed));
            out.push(fact("Night owl", value, "from 18h00 onwards"));
        }
    }
    let steps: usize = y
        .months
        .iter()
        .map(|m| m.work[stats::COMPLETED].steps)
        .sum();
    if steps > 0 {
        out.push(fact(
            "Steps crossed off",
            steps.to_string(),
            "small victories",
        ));
    }
    out
}

/// What was deleted, from the counters: overdue tasks were also still to be done.
fn deleted(gone: [u32; 5]) -> Option<Fact> {
    let [done, pending, routine, late, cancelled] = gone.map(|n| n as usize);
    let (pending, other) = (pending + late, routine + cancelled);
    if done + pending + other == 0 {
        return None;
    }
    let mut detail = format!("and {pending} still to do");
    if other > 0 {
        detail += &format!(", {}", count(other, "other", "others"));
    }
    let value = count(done, "done", "done");
    Some(fact("Deleted", value, detail))
}

/// Fills the tab. `shown` is the `store` after the tag filter.
pub fn show(
    ui: &MainWindow,
    shown: &Store,
    store: &Store,
    hidden: &BTreeSet<String>,
    (year, metric, month): (i32, i32, usize),
    now: NaiveDateTime,
) {
    let mut y = stats::year(shown, year, now, hidden);
    let data = ui.global::<Stats>();
    data.set_year(year.to_string().into());
    let filtered = filter::tags(store).iter().any(|t| hidden.contains(t));
    data.set_filtered(filtered);
    // Deleted tasks have no known tag, so they are left out while the filter is on.
    let gone = match store.deleted.get(&year) {
        Some(&counts) if !filtered => counts,
        _ => [0; 5],
    };
    for (state, n) in y.states.iter_mut().zip(gone) {
        *state += n as usize;
    }
    let (title, detail) = persona(&y);
    data.set_persona(title.into());
    data.set_persona_detail(detail.into());
    let total: usize = y.states.iter().sum();
    data.set_total(count(total, "task", "tasks").into());
    data.set_no_tasks(total == 0);
    data.set_done_percent(format!("{}%", stats::percents(&y.states)[0]).into());
    data.set_ring(view::model(ring(&y)));
    data.set_tags(view::model(tags(&y, store)));
    let (columns, note) = days(&y);
    data.set_days(view::model(columns));
    data.set_days_note(note.into());
    data.set_metric(metric);
    data.set_month(month as i32);
    let month = month.min(11);
    let (shares, count) = months(&y, metric, month);
    data.set_months_empty(shares.iter().all(|s| s.part == 0.0));
    data.set_months(view::model(shares));
    data.set_month_count(count.into());
    data.set_month_tags(view::model(month_tags(&y, store, metric, month)));
    data.set_rankings(view::model(rankings(&y)));
    let (highlights, meters) = routines(&y);
    data.set_highlights(view::model(highlights));
    data.set_routines(view::model(meters));
    let mut tiles = facts(&y);
    tiles.extend(deleted(gone));
    data.set_facts(view::model(tiles));
}
