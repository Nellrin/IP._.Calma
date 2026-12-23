//! Puts the figures from `stats` into words for the "Wrapped" tab.

use crate::model::{Store, fmt_minutes};
use crate::stats::{self, Year};
use crate::ui::{Column, Fact, MainWindow, Meter, Share, Stats};
use crate::view::{self, MONTHS};
use crate::{clock, filter};
use chrono::{Datelike, NaiveDateTime};
use slint::ComponentHandle;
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
    clock::chart(&y.states, (330.0, 480.0))
        .into_iter()
        .enumerate()
        .map(|(i, (path, ..))| Share {
            label: stats::STATES[i].into(),
            value: y.states[i].to_string().into(),
            percent: format!("{}%", percents[i]).into(),
            path: path.into(),
            x: -1.0,
            y: -1.0,
        })
        .collect()
}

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

fn tags(y: &Year) -> Vec<Meter> {
    let most = y.tags.first().map_or(1, |t| t.tasks);
    let mut out: Vec<Meter> = y
        .tags
        .iter()
        .take(TOP)
        .map(|t| Meter {
            name: t.name.as_str().into(),
            detail: hours(t).into(),
            value: ratio(t.tasks, most),
            extra: 0.0,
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
            extra: 0.0,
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

/// The value of a month in the chosen measure, for the slice and for the text.
fn month_value(m: &stats::Month, metric: i32) -> (usize, String) {
    let split = |tasks: usize, steps: usize| {
        let mut text = count(tasks, "task", "tasks");
        if steps > 0 {
            text += &format!(" · {}", count(steps, "step", "steps"));
        }
        (tasks + steps, text)
    };
    match metric {
        0 => split(m.created, m.created_steps),
        1 => split(m.done, m.done_steps),
        2 => (m.late, count(m.late, "delay", "delays")),
        _ => (m.minutes as usize, fmt_minutes(m.minutes)),
    }
}

fn months(y: &Year, metric: i32, chosen: usize) -> (Vec<Share>, String) {
    let (values, texts): (Vec<usize>, Vec<String>) =
        y.months.iter().map(|m| month_value(m, metric)).unzip();
    let percents = stats::percents(&values);
    let shares = clock::chart(&values, (0.0, 480.0))
        .into_iter()
        .enumerate()
        .map(|(i, (path, x, y))| {
            // Only the large slices have room for the name; the list has all of them.
            let fits = percents[i] >= 7;
            Share {
                label: MONTHS[i].chars().take(3).collect::<String>().into(),
                value: texts[i].as_str().into(),
                percent: format!("{}%", percents[i]).into(),
                path: path.into(),
                x: if fits { x } else { -1.0 },
                y: if fits { y } else { -1.0 },
            }
        })
        .collect();
    let what = ["created", "completed", "overdue", "occupied"][metric.clamp(0, 3) as usize];
    let detail = if values.iter().all(|&v| v == 0) {
        "There is no data for this year.".into()
    } else {
        format!(
            "{}: {} ({what}, {}% of the year)",
            MONTHS[chosen], texts[chosen], percents[chosen]
        )
    };
    (shares, detail)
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
        out.push(fact(
            "Longest streak",
            value,
            "in a row with something done",
        ));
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
    let done: Vec<usize> = y.months.iter().map(|m| m.done + m.done_steps).collect();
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
    let steps: usize = y.months.iter().map(|m| m.done_steps).sum();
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
    data.set_tags(view::model(tags(&y)));
    let (columns, note) = days(&y);
    data.set_days(view::model(columns));
    data.set_days_note(note.into());
    data.set_metric(metric);
    data.set_month(month as i32);
    let (shares, detail) = months(&y, metric, month.min(11));
    data.set_months(view::model(shares));
    data.set_month_detail(detail.into());
    let (highlights, meters) = routines(&y);
    data.set_highlights(view::model(highlights));
    data.set_routines(view::model(meters));
    let mut tiles = facts(&y);
    tiles.extend(deleted(gone));
    data.set_facts(view::model(tiles));
}
