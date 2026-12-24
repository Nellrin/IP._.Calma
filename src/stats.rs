//! The "Wrapped" figures: a year seen through the tasks. No interface, fully testable.

use crate::model::*;
use chrono::{Datelike, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Bound::{Excluded, Included};

/// Ring states, in this order (the colours are in `Theme.state`).
pub const STATES: [&str; 5] = ["Completed", "To do", "Routines", "Overdue", "Cancelled"];
const DONE: usize = 0;
const PENDING: usize = 1;
const ROUTINE: usize = 2;
const LATE: usize = 3;
const CANCELLED: usize = 4;

#[derive(Default, Debug, PartialEq)]
pub struct Tag {
    pub name: String,
    pub tasks: usize,
    /// Minutes already spent and still to be spent until the end of the year.
    pub spent: u32,
    pub left: u32,
}

#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct Load {
    pub tasks: usize,
    pub minutes: u32,
}

/// What a month can be measured by.
pub const CREATED: usize = 0;
pub const COMPLETED: usize = 1;
pub const OVERDUE: usize = 2;

/// Tasks, steps and their time. A step counts apart from its task, on its own day.
#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct Work {
    pub tasks: usize,
    pub steps: usize,
    pub minutes: u32,
}

impl Work {
    pub fn add(&mut self, other: Work) {
        self.tasks += other.tasks;
        self.steps += other.steps;
        self.minutes = self.minutes.saturating_add(other.minutes);
    }
}

#[derive(Default, Clone, Debug, PartialEq)]
pub struct Month {
    /// By `CREATED`, `COMPLETED` and `OVERDUE`.
    pub work: [Work; 3],
    /// The same, for each tag.
    pub tags: [BTreeMap<String, Work>; 3],
    /// What is scheduled in that month.
    pub load: Load,
    /// Completed after the deadline, and still not completed (or a repetition missed).
    pub late: usize,
    pub missed: usize,
}

#[derive(Default, Debug, PartialEq)]
pub struct Routine {
    pub name: String,
    pub tag: String,
    pub done: usize,
    pub missed: usize,
    /// Minutes spent on the completed occurrences.
    pub spent: u32,
    pub best: usize,
}

#[derive(Default, Debug)]
pub struct Year {
    pub states: [usize; 5],
    /// From the one with the most tasks to the one with the fewest.
    pub tags: Vec<Tag>,
    /// Monday to Sunday: what is scheduled, what was completed and what was late.
    pub weekdays: [Load; 7],
    pub finished: [usize; 7],
    pub delayed: [usize; 7],
    pub months: [Month; 12],
    pub routines: Vec<Routine>,
    /// The day with the most things done, and how many.
    pub best_day: Option<(NaiveDate, usize)>,
    /// Longest run of consecutive days with something done.
    pub streak: usize,
    /// Minutes spent on what was completed.
    pub spent: u32,
    pub on_time: usize,
    pub done_late: usize,
    /// (task, days past the deadline).
    pub worst_delay: Option<(String, i64)>,
    /// (task, days waiting).
    pub oldest: Option<(String, i64)>,
    /// (task, steps).
    pub pickiest: Option<(String, usize)>,
    /// Tasks with a time, and how many of them are before noon or from 18h onwards.
    pub timed: usize,
    pub morning: usize,
    pub evening: usize,
}

/// Whole percentages that add up to 100 (largest remainder rounding).
pub fn percents(counts: &[usize]) -> Vec<u32> {
    let total: usize = counts.iter().sum();
    if total == 0 {
        return vec![0; counts.len()];
    }
    let mut out: Vec<u32> = counts.iter().map(|&c| (c * 100 / total) as u32).collect();
    let mut rest: Vec<usize> = (0..counts.len()).collect();
    rest.sort_by_key(|&i| std::cmp::Reverse(counts[i] * 100 % total));
    let missing = 100 - out.iter().sum::<u32>();
    for &i in rest.iter().take(missing as usize) {
        out[i] += 1;
    }
    out
}

/// The days of the series between `from` and `to`, and whether each one was completed.
/// Completing early (a Friday task done on Wednesday) counts for the next occurrence.
fn occurrences(t: &Task, from: NaiveDate, to: NaiveDate) -> Vec<(NaiveDate, bool)> {
    let done: BTreeSet<NaiveDate> = t.history.iter().copied().collect();
    let mut previous = from.pred_opt().unwrap_or(from);
    from.iter_days()
        .take_while(|d| *d <= to)
        .filter(|d| t.scheduled(*d))
        .map(|d| {
            let hit = done
                .range((Excluded(previous), Included(d)))
                .next()
                .is_some();
            previous = d;
            (d, hit)
        })
        .collect()
}

fn walk_steps<'a>(steps: &'a [Step], visit: &mut impl FnMut(&'a Step)) {
    for s in steps {
        visit(s);
        walk_steps(&s.steps, visit);
    }
}

/// The larger of `best` and `(name, n)`; on a tie the first one is kept.
fn keep_max<T: Ord + Copy>(best: &mut Option<(String, T)>, name: &str, n: T) {
    if best.as_ref().is_none_or(|(_, b)| n > *b) {
        *best = Some((name.to_string(), n));
    }
}

/// Deletes the task and records the state it was in, for every year in which it counted.
pub fn delete(store: &mut Store, id: u64, now: NaiveDateTime) {
    let Some(task) = store.remove(id) else { return };
    let dates = [
        task.created,
        task.done,
        task.start.map(|d| d.date()),
        task.end.map(|d| d.date()),
    ];
    let years = dates.iter().flatten().map(Datelike::year);
    let first = years.clone().min().unwrap_or(now.year());
    // A repeating task does not count in years that have not started.
    let last = match task.repeats() {
        true => now.year(),
        false => years.max().unwrap_or(now.year()),
    };
    let alone = Store {
        tasks: vec![task],
        ..Store::default()
    };
    for y in first.max(now.year() - 50)..=last.min(now.year() + 50) {
        let states = year(&alone, y, now, &BTreeSet::new()).states;
        if states == [0; 5] {
            continue;
        }
        let total = store.deleted.entry(y).or_default();
        for (sum, n) in total.iter_mut().zip(states) {
            *sum = sum.saturating_add(n as u32);
        }
    }
}

fn weekday(d: NaiveDate) -> usize {
    d.weekday().num_days_from_monday() as usize
}

impl Year {
    /// Counts `work` on a day, for the month and for each of the tags.
    fn count(&mut self, names: &[&str], measure: usize, day: NaiveDate, work: Work) {
        let month = &mut self.months[day.month0() as usize];
        month.work[measure].add(work);
        for name in names {
            let tag = month.tags[measure].entry((*name).to_string());
            tag.or_default().add(work);
        }
    }

    fn schedule(&mut self, day: NaiveDate, minutes: u32) {
        let month = &mut self.months[day.month0() as usize].load;
        for load in [month, &mut self.weekdays[weekday(day)]] {
            load.tasks += 1;
            load.minutes = load.minutes.saturating_add(minutes);
        }
    }
}

/// The figures for a year. `store` is already filtered; `hidden` removes the hidden tags.
pub fn year(store: &Store, year: i32, now: NaiveDateTime, hidden: &BTreeSet<String>) -> Year {
    let today = now.date();
    let mut out = Year::default();
    let Some((first, last)) =
        NaiveDate::from_ymd_opt(year, 1, 1).zip(NaiveDate::from_ymd_opt(year, 12, 31))
    else {
        return out;
    };
    let inside = |d: &NaiveDate| d.year() == year;
    let one = |tasks, steps, minutes| Work {
        tasks,
        steps,
        minutes,
    };
    let mut tags: BTreeMap<&str, Tag> = BTreeMap::new();
    let mut completions: BTreeMap<NaiveDate, usize> = BTreeMap::new();

    for t in &store.tasks {
        let minutes = t.total();
        let untagged = t.tags.is_empty().then_some(NO_TAG);
        let names: Vec<&str> = t
            .tags
            .iter()
            .map(String::as_str)
            .chain(untagged)
            .filter(|n| !hidden.contains(*n))
            .collect();
        let mut steps = 0;
        walk_steps(&t.steps, &mut |s| {
            steps += 1;
            if let Some(d) = s.created.or(t.created).filter(inside) {
                out.count(&names, CREATED, d, one(0, 1, 0));
            }
            if let Some(d) = s.done.filter(inside) {
                out.count(&names, COMPLETED, d, one(0, 1, 0));
                *completions.entry(d).or_default() += 1;
            }
        });
        if let Some(d) = t.created.filter(inside) {
            out.count(&names, CREATED, d, one(1, 0, 0));
        }
        // Time goes to the month in which each step was created or completed. For a
        // repeating task, a day in the history already has the whole task.
        // shortcut: a step keeps only its last completion, so a repetition left halfway
        // loses its time at the next one; keep a history per step if that matters.
        t.spread(
            &|s| s.and_then(|s| s.created).or(t.created),
            &mut |d, minutes| {
                if inside(&d) {
                    out.count(&names, CREATED, d, one(0, 0, minutes));
                }
            },
        );
        t.spread(
            &|s| match s {
                Some(s) => s.done.filter(|d| !t.history.contains(d)),
                None if t.repeats() => None,
                None => t.done,
            },
            &mut |d, minutes| {
                if inside(&d) {
                    out.count(&names, COMPLETED, d, one(0, 0, minutes));
                }
            },
        );

        // Which ring state it has, and the time spent and remaining. `None`: not in this year.
        let (state, spent, left) = if t.repeats() {
            for &d in t.history.iter().filter(|d| inside(d)) {
                out.count(&names, COMPLETED, d, one(1, 0, minutes));
                *completions.entry(d).or_default() += 1;
            }
            let from = t.series_start().map_or(first, |s| s.max(first));
            let mut to = t.end.map_or(last, |e| e.date().min(last));
            if let Some(c) = t.cancelled {
                to = to.min(c.pred_opt().unwrap_or(c));
                if c < first {
                    continue;
                }
            }
            if from > last || t.end.is_some_and(|e| e.date() < first) {
                continue;
            }
            for d in from.iter_days().take_while(|d| *d <= to) {
                if t.scheduled(d) {
                    out.schedule(d, minutes);
                }
            }

            // Completions always count; misses only since history began.
            let tracked = t.since.map_or(from, |s| s.max(from));
            let past = occurrences(t, from, to.min(today));
            let mut routine = Routine {
                name: t.name.clone(),
                tag: t.primary_tag().to_string(),
                ..Routine::default()
            };
            let mut run = 0;
            for &(d, hit) in &past {
                if hit {
                    routine.done += 1;
                    run += 1;
                    routine.best = routine.best.max(run);
                } else if d < today {
                    // Today has not been missed yet.
                    run = 0;
                    if d >= tracked {
                        routine.missed += 1;
                        out.count(&names, OVERDUE, d, one(1, 0, minutes));
                        out.months[d.month0() as usize].missed += 1;
                        out.delayed[weekday(d)] += 1;
                    }
                }
            }
            routine.spent = minutes.saturating_mul(routine.done as u32);
            let done_today = past.iter().any(|&(d, hit)| hit && d == today);
            let remaining = from
                .max(today)
                .iter_days()
                .take_while(|d| *d <= to)
                .filter(|d| t.scheduled(*d) && !(done_today && *d == today))
                .count() as u32;
            let spent = routine.spent;
            if routine.done + routine.missed > 0 {
                out.routines.push(routine);
            }
            if let Repeat::At(at) = t.repeat {
                out.timed += 1;
                out.morning += usize::from(at.hour() < 12);
                out.evening += usize::from(at.hour() >= 18);
            }
            match t.cancelled {
                Some(_) => (CANCELLED, spent, 0),
                None => (ROUTINE, spent, minutes.saturating_mul(remaining)),
            }
        } else {
            let deadline = t.end.or(t.start);
            let day = deadline.map(|d| d.date()).or(t.done).or(t.created);
            if let Some(done) = t.done.filter(inside) {
                out.count(&names, COMPLETED, done, one(1, 0, 0));
                *completions.entry(done).or_default() += 1;
            }
            let Some(day) = day.filter(inside) else {
                continue;
            };
            let delay = deadline
                .zip(t.done)
                .map(|(d, done)| (done - d.date()).num_days());
            let overdue = t.done.is_none() && deadline.is_some_and(|d| d < now);
            let finished_late = delay.is_some_and(|d| d > 0);
            if t.cancelled.is_none() {
                if deadline.is_some() {
                    out.schedule(day, minutes);
                }
                if overdue || finished_late {
                    // Only what was not ready by the deadline is late.
                    let in_time = |done: Option<NaiveDate>| done.filter(|d| *d <= day);
                    let ready =
                        t.spread(&|s| in_time(s.map_or(t.done, |s| s.done)), &mut |_, _| {});
                    let open = |p: &[usize]| in_time(t.step(p).and_then(|s| s.done)).is_none();
                    let pending = t
                        .step_paths()
                        .iter()
                        .filter(|p| (1..=p.len()).all(|n| open(&p[..n])))
                        .count();
                    out.count(&names, OVERDUE, day, one(1, pending, minutes - ready));
                    let month = &mut out.months[day.month0() as usize];
                    month.late += usize::from(finished_late);
                    month.missed += usize::from(overdue);
                    out.delayed[weekday(day)] += 1;
                }
                if let Some(time) = t.start.or(t.end).map(|d| d.time())
                    && time != NaiveTime::MIN
                {
                    out.timed += 1;
                    out.morning += usize::from(time.hour() < 12);
                    out.evening += usize::from(time.hour() >= 18);
                }
            }
            let (_, left) = t.time(&[], today);
            if t.cancelled.is_some() {
                (CANCELLED, minutes - left, 0)
            } else if t.done.is_some() {
                match delay {
                    Some(d) if d > 0 => {
                        out.done_late += 1;
                        keep_max(&mut out.worst_delay, &t.name, d);
                    }
                    _ => out.on_time += 1,
                }
                (DONE, minutes, 0)
            } else {
                if let Some(c) = t.created {
                    let waiting = (today - c).num_days();
                    if waiting > 0 {
                        keep_max(&mut out.oldest, &t.name, waiting);
                    }
                }
                let state = if overdue { LATE } else { PENDING };
                (state, minutes - left, left)
            }
        };
        out.states[state] += 1;
        if steps > 1 {
            keep_max(&mut out.pickiest, &t.name, steps);
        }
        for name in names {
            let tag = tags.entry(name).or_insert_with(|| Tag {
                name: name.to_string(),
                ..Tag::default()
            });
            tag.tasks += 1;
            tag.spent = tag.spent.saturating_add(spent);
            tag.left = tag.left.saturating_add(left);
        }
    }

    out.spent = out
        .months
        .iter()
        .fold(0, |sum, m| sum.saturating_add(m.work[COMPLETED].minutes));
    out.tags = tags.into_values().collect();
    out.tags
        .sort_by_key(|t| std::cmp::Reverse((t.tasks, t.spent.saturating_add(t.left))));
    let mut run = 0;
    let mut previous = None::<NaiveDate>;
    for (&day, &n) in &completions {
        run = match previous.and_then(|p| p.succ_opt()) {
            Some(next) if next == day => run + 1,
            _ => 1,
        };
        previous = Some(day);
        out.streak = out.streak.max(run);
        out.finished[weekday(day)] += n;
        if out.best_day.is_none_or(|(_, best)| n > best) {
            out.best_day = Some((day, n));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, day).unwrap()
    }
    fn at(m: u32, day: u32, h: u32) -> Option<NaiveDateTime> {
        d(m, day).and_hms_opt(h, 0, 0)
    }
    fn one_off(name: &str, deadline: Option<NaiveDateTime>, done: Option<NaiveDate>) -> Task {
        Task {
            name: name.into(),
            tags: vec!["Home".into()],
            minutes: 60,
            end: deadline,
            done,
            created: Some(d(11, 1)),
            ..Task::default()
        }
    }

    #[test]
    fn states_months_and_records() {
        let mut steps = one_off("with steps", at(12, 30, 9), None);
        steps.steps = vec![
            Step {
                title: "a".into(),
                done: Some(d(12, 3)),
                created: Some(d(12, 1)),
                ..Step::default()
            },
            Step::default(),
        ];
        let store = Store {
            tasks: vec![
                one_off("on time", at(12, 2, 9), Some(d(12, 1))),
                one_off("late", at(12, 1, 9), Some(d(12, 2))),
                one_off("overdue", at(11, 20, 9), None),
                steps,
                Task {
                    cancelled: Some(d(12, 1)),
                    ..one_off("gave up", at(12, 5, 9), None)
                },
                // From another year: not counted.
                one_off(
                    "2025",
                    NaiveDate::from_ymd_opt(2025, 5, 5)
                        .unwrap()
                        .and_hms_opt(9, 0, 0),
                    None,
                ),
            ],
            ..Store::default()
        };
        let y = year(&store, 2026, at(12, 23, 12).unwrap(), &BTreeSet::new());
        // Completed, to do, routines, overdue, cancelled.
        assert_eq!(y.states, [2, 1, 0, 1, 1]);
        assert_eq!((y.on_time, y.done_late), (1, 1));
        assert_eq!(y.worst_delay, Some(("late".into(), 1)));
        assert_eq!(y.oldest, Some(("overdue".into(), 52)));
        assert_eq!(y.pickiest, Some(("with steps".into(), 2)));
        // 1, 2 and 3 December have things done.
        assert_eq!(y.streak, 3);
        let work = |tasks, steps, minutes| Work {
            tasks,
            steps,
            minutes,
        };
        let december = &y.months[11];
        assert_eq!(
            december.work,
            [work(0, 1, 0), work(2, 1, 120), work(1, 0, 60)]
        );
        assert_eq!(december.tags[COMPLETED]["Home"], december.work[COMPLETED]);
        let load = Load {
            tasks: 3,
            minutes: 180,
        };
        assert_eq!(
            (december.load, december.late, december.missed),
            (load, 1, 0)
        );
        assert_eq!((y.months[10].late, y.months[10].missed), (0, 1));
        // The old step (without a date) counts in the month the task was created.
        assert_eq!(y.months[10].work[CREATED], work(6, 1, 360));
        // Tuesday 1, Wednesday 2 and Thursday 3; the deadlines missed were on a Tuesday
        // and a Friday.
        assert_eq!(y.finished, [0, 1, 1, 1, 0, 0, 0]);
        assert_eq!(y.delayed, [0, 1, 0, 0, 1, 0, 0]);
        assert_eq!(
            y.tags,
            [Tag {
                name: "Home".into(),
                tasks: 5,
                spent: 120,
                left: 120,
            }]
        );
        let hidden = BTreeSet::from(["Home".to_string()]);
        assert!(
            year(&store, 2026, at(12, 23, 12).unwrap(), &hidden)
                .tags
                .is_empty()
        );
    }

    #[test]
    fn each_step_counts_its_time_in_its_own_month() {
        let step = |minutes, done| Step {
            minutes,
            done,
            ..Step::default()
        };
        // 10 h due on 10 December, with 3h40 done in November and 1 h after the deadline.
        let mut task = Task {
            minutes: 600,
            created: Some(d(10, 5)),
            steps: vec![
                step(220, Some(d(11, 20))),
                step(60, Some(d(12, 15))),
                step(30, None),
            ],
            ..one_off("exam", at(12, 10, 9), None)
        };
        let now = at(12, 23, 12).unwrap();
        let figures = |task: &Task| {
            let store = Store {
                tasks: vec![task.clone()],
                ..Store::default()
            };
            year(&store, 2026, now, &BTreeSet::new())
        };
        let y = figures(&task);
        let minutes =
            |y: &Year, measure: usize| y.months.each_ref().map(|m| m.work[measure].minutes);
        assert_eq!(minutes(&y, CREATED)[9], 600);
        assert_eq!(minutes(&y, COMPLETED)[10..], [220, 60]);
        // Late: everything that was not ready on 10 December.
        assert_eq!(minutes(&y, OVERDUE)[10..], [0, 380]);
        assert_eq!(y.months[11].work[OVERDUE].steps, 2);
        assert_eq!((y.tags[0].spent, y.tags[0].left, y.spent), (280, 320, 280));

        // Unticking takes the hours back out of that month; ticking again adds them to
        // the month in which it is ticked.
        task.set_done(&[0], false, now.date());
        assert_eq!(minutes(&figures(&task), COMPLETED)[10..], [0, 60]);
        task.set_done(&[0], true, now.date());
        assert_eq!(minutes(&figures(&task), COMPLETED)[10..], [0, 280]);
        // Completing the task adds only what its steps had not counted.
        task.set_done(&[], true, now.date());
        assert_eq!(minutes(&figures(&task), COMPLETED)[10..], [0, 600]);
        assert_eq!(figures(&task).spent, 600);
    }

    #[test]
    fn deleting_keeps_the_count_but_not_the_task() {
        let now = at(12, 23, 12).unwrap();
        let daily = Task {
            repeat: Repeat::Anytime,
            created: NaiveDate::from_ymd_opt(2025, 3, 1),
            ..Task::default()
        };
        let mut store = Store::default();
        for t in [
            one_off("done", at(12, 2, 9), Some(d(12, 1))),
            one_off("overdue", at(11, 20, 9), None),
            daily,
        ] {
            store.upsert(t);
        }
        for id in 1..=3 {
            delete(&mut store, id, now);
        }
        delete(&mut store, 3, now); // already gone: not counted again
        assert!(store.tasks.is_empty());
        assert_eq!(store.deleted[&2026], [1, 0, 1, 1, 0]);
        // The repeating task dated from 2025 and does not count in 2027.
        assert_eq!(store.deleted[&2025], [0, 0, 1, 0, 0]);
        assert_eq!(store.deleted.len(), 2);
    }

    #[test]
    fn routines_count_hits_and_misses_since_tracking() {
        let daily = Task {
            name: "read".into(),
            repeat: Repeat::Anytime,
            minutes: 30,
            created: Some(d(12, 1)),
            since: Some(d(12, 18)),
            history: vec![d(12, 10), d(12, 18), d(12, 19), d(12, 21), d(12, 23)],
            ..Task::default()
        };
        // Weekly on Fridays (first: 4 Dec), completed once on the Wednesday before.
        let weekly = Task {
            name: "water".into(),
            repeat: Repeat::Anytime,
            every: Every::Week,
            created: Some(d(12, 4)),
            since: Some(d(12, 4)),
            history: vec![d(12, 9)],
            ..Task::default()
        };
        let store = Store {
            tasks: vec![daily, weekly],
            ..Store::default()
        };
        let y = year(&store, 2026, at(12, 23, 12).unwrap(), &BTreeSet::new());
        assert_eq!(y.states, [0, 0, 2, 0, 0]);
        let r = &y.routines[0];
        // 10, 18, 19, 21 and 23 completed; misses only since history began: 20 and 22.
        assert_eq!((r.done, r.missed, r.best, r.spent), (5, 2, 2, 150));
        // Fridays 4, 11 and 18: only the 11th (done on the 9th) was completed.
        let r = &y.routines[1];
        assert_eq!((r.done, r.missed), (1, 2));
        assert_eq!(y.best_day.map(|(_, n)| n), Some(1));
        // Time taken: the whole schedule of the series, not only what has passed.
        assert_eq!(y.weekdays.iter().map(|w| w.tasks).sum::<usize>(), 31 + 4);
        // Remaining: from the 24th to the 31st (the 23rd is already done).
        assert_eq!(y.tags[0].left, 8 * 30);
        // Five times half an hour; nothing beside it in the months.
        assert_eq!((y.months[11].work[COMPLETED].minutes, y.spent), (150, 150));
        assert_eq!(y.months[11].missed, 4);
    }

    #[test]
    fn percentages_add_up() {
        assert_eq!(percents(&[1, 1, 1]), [34, 33, 33]);
        assert_eq!(percents(&[0, 0]), [0, 0]);
    }
}
