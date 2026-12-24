//! Task data and rules. No interface code, so everything is testable.

use chrono::{Datelike, Local, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A step and up to five levels of sub-steps.
pub const MAX_DEPTH: usize = 6;
/// The longest time a task or a step can be given.
pub const MAX_MINUTES: u32 = 100_000;
/// Duration used to draw a task that has no estimated time.
pub const DEFAULT_MINUTES: u32 = 30;
pub const DAY_END: u32 = 24 * 60;

/// Tag colours: six quiet tones and nine livelier ones. None is red, which means overdue.
pub const PALETTE: [u32; 15] = [
    0x7FB285, 0x6FB3AB, 0x8FB0D6, 0xB0A4D0, 0xCC9BB4, 0xAAB7BD, 0x45C57F, 0x2FB8A6, 0x4FA8E8,
    0x7C8CF0, 0xB07CE8, 0xE07AC0, 0xF0A35E, 0xDBB43C, 0x9FC745,
];
/// The old palette (ten colours) and the new colour that stands for each one.
const OLD_PALETTE: [(u32, usize); 10] = [
    (0x8FBF9F, 0),
    (0x5FB3B3, 1),
    (0x7FAEDB, 2),
    (0xA99FD0, 3),
    (0xCF8FA6, 4),
    (0xD98E73, 4),
    (0xD9A45B, 5),
    (0xD9C58B, 5),
    (0x9DB86A, 0),
    (0x93A7B5, 5),
];
pub const NO_TAG: &str = "Untagged";

pub fn now() -> NaiveDateTime {
    Local::now().naive_local()
}

/// Path to a node: empty = the task itself, [1, 0] = 1st sub-step of the 2nd step.
pub type Path = Vec<usize>;

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct Step {
    pub title: String,
    /// Day on which it was completed.
    pub done: Option<NaiveDate>,
    pub steps: Vec<Step>,
    /// Day on which it was created (older ones lack it).
    pub created: Option<NaiveDate>,
    /// Time required, 0 = not estimated.
    pub minutes: u32,
}

impl Step {
    /// Minutes it takes: its own estimate, or its sub-steps together if they take longer.
    pub fn total(&self) -> u32 {
        self.minutes.max(sum(&self.steps, Step::total))
    }
}

fn sum(steps: &[Step], minutes: impl Fn(&Step) -> u32) -> u32 {
    steps
        .iter()
        .fold(0, |total, s| total.saturating_add(minutes(s)))
}

#[derive(Serialize, Deserialize, Clone, Copy, Default, Debug, PartialEq)]
pub enum Repeat {
    #[default]
    Never,
    /// Repeats at a set time (`Every` says how often).
    #[serde(alias = "DailyAt")]
    At(NaiveTime),
    /// Repeats once on the day, at any time.
    #[serde(alias = "DailyAnytime")]
    Anytime,
}

#[derive(Serialize, Deserialize, Clone, Copy, Default, Debug, PartialEq)]
pub enum Every {
    #[default]
    Day,
    Week,
    Month,
    Year,
}

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
#[serde(default)]
pub struct Task {
    pub id: u64,
    pub name: String,
    pub desc: String,
    pub tags: Vec<String>,
    pub minutes: u32,
    pub start: Option<NaiveDateTime>,
    pub end: Option<NaiveDateTime>,
    pub repeat: Repeat,
    /// End time of a task that repeats at a set time.
    pub until: Option<NaiveTime>,
    pub done: Option<NaiveDate>,
    pub steps: Vec<Step>,
    pub created: Option<NaiveDate>,
    pub every: Every,
    /// Interval between repetitions (days, weeks...); 0 counts as 1.
    pub interval: u32,
    /// Weekly repetition: one bit per day, starting on Monday. 0 = the start day.
    pub weekdays: u8,
    /// Dates on which the repetition does not occur.
    pub skip: Vec<NaiveDate>,
    /// Identifier in the calendar it came from, so that it is not imported twice.
    pub uid: String,
    /// Day on which it was given up. Once cancelled, it leaves the list and the calendar.
    pub cancelled: Option<NaiveDate>,
    /// Days on which a repetition was completed.
    pub history: Vec<NaiveDate>,
    /// When history starts: nothing before it counts as missed.
    pub since: Option<NaiveDate>,
}

fn minute_of(t: NaiveTime) -> u32 {
    t.hour() * 60 + t.minute()
}

impl Task {
    pub fn primary_tag(&self) -> &str {
        self.tags.first().map_or(NO_TAG, String::as_str)
    }

    pub fn repeats(&self) -> bool {
        self.repeat != Repeat::Never
    }

    /// For a daily task, a completion only holds for that day.
    fn counts(&self, done: Option<NaiveDate>, today: NaiveDate) -> bool {
        if self.repeats() {
            done == Some(today)
        } else {
            done.is_some()
        }
    }

    pub fn step(&self, path: &[usize]) -> Option<&Step> {
        let (&first, rest) = path.split_first()?;
        let mut s = self.steps.get(first)?;
        for &i in rest {
            s = s.steps.get(i)?;
        }
        Some(s)
    }

    fn done_slot(&mut self, path: &[usize]) -> Option<&mut Option<NaiveDate>> {
        let Some((&first, rest)) = path.split_first() else {
            return Some(&mut self.done);
        };
        let mut s = self.steps.get_mut(first)?;
        for &i in rest {
            s = s.steps.get_mut(i)?;
        }
        Some(&mut s.done)
    }

    /// Completed in its own right (regardless of its parents).
    pub fn own_done(&self, path: &[usize], today: NaiveDate) -> bool {
        let done = if path.is_empty() {
            self.done
        } else {
            self.step(path).and_then(|s| s.done)
        };
        self.counts(done, today)
    }

    /// Completed in its own right or because a parent was completed.
    pub fn is_done(&self, path: &[usize], today: NaiveDate) -> bool {
        (0..=path.len()).any(|n| self.own_done(&path[..n], today))
    }

    /// Ticking changes only the node itself; unticking also reopens its parents.
    /// Undoing a mistake on the task therefore restores its steps as they were.
    pub fn set_done(&mut self, path: &[usize], value: bool, today: NaiveDate) {
        if value {
            if let Some(slot) = self.done_slot(path) {
                *slot = Some(today);
            }
            if path.is_empty() && self.repeats() && !self.history.contains(&today) {
                self.history.push(today);
            }
            return;
        }
        // Unticking reopens the parents, and therefore today's repetition as well.
        self.history.retain(|d| *d != today);
        for n in 0..=path.len() {
            if let Some(slot) = self.done_slot(&path[..n]) {
                *slot = None;
            }
        }
    }

    /// All step paths, in the order they appear.
    pub fn step_paths(&self) -> Vec<Path> {
        paths_of(&self.steps)
    }

    /// (completed, total) steps below a node.
    pub fn progress(&self, path: &[usize], today: NaiveDate) -> (usize, usize) {
        fn count(t: &Task, steps: &[Step], above: bool, today: NaiveDate) -> (usize, usize) {
            steps.iter().fold((0, 0), |(done, total), s| {
                let own = above || t.counts(s.done, today);
                let (d, n) = count(t, &s.steps, own, today);
                (done + usize::from(own) + d, total + 1 + n)
            })
        }
        let steps = self.step(path).map_or(&self.steps, |s| &s.steps);
        count(self, steps, self.is_done(path, today), today)
    }

    /// Minutes the task takes: the "time required" or, without one, its same-day interval;
    /// more if its steps add up to more.
    pub fn total(&self) -> u32 {
        let own = if self.minutes > 0 {
            self.minutes
        } else {
            let span = match (self.repeat, self.start, self.end) {
                (Repeat::At(at), ..) => self.until.map(|u| u - at),
                (Repeat::Never, Some(s), Some(e)) if s.date() == e.date() => {
                    // "All day" does not mean 24 hours of work.
                    let all_day = s.time() == NaiveTime::MIN && (e.hour(), e.minute()) == (23, 59);
                    (!all_day).then(|| e - s)
                }
                _ => None,
            };
            span.map_or(0, |d| d.num_minutes().max(0) as u32)
        };
        own.max(sum(&self.steps, Step::total))
    }

    /// (minutes a node takes, minutes still to be done): each completed step takes its
    /// time off everything above it.
    pub fn time(&self, path: &[usize], today: NaiveDate) -> (u32, u32) {
        fn left(t: &Task, s: &Step, today: NaiveDate) -> u32 {
            if t.counts(s.done, today) {
                return 0;
            }
            s.total() - sum(&s.steps, |c| c.total() - left(t, c, today))
        }
        let (total, steps) = match self.step(path) {
            Some(s) => (s.total(), &s.steps),
            None => (self.total(), &self.steps),
        };
        if self.is_done(path, today) {
            return (total, 0);
        }
        (
            total,
            total - sum(steps, |s| s.total() - left(self, s, today)),
        )
    }

    /// Gives each day its minutes. `day` says when a node (`None` = the task) was completed,
    /// created...; a node counts what its steps have not counted yet, and one without a day
    /// leaves its time to the node above. Returns the minutes given.
    pub fn spread(
        &self,
        day: &dyn Fn(Option<&Step>) -> Option<NaiveDate>,
        add: &mut dyn FnMut(NaiveDate, u32),
    ) -> u32 {
        fn walk(
            node: Option<&Step>,
            (total, steps): (u32, &[Step]),
            day: &dyn Fn(Option<&Step>) -> Option<NaiveDate>,
            add: &mut dyn FnMut(NaiveDate, u32),
        ) -> u32 {
            let inner = steps.iter().fold(0u32, |n, s| {
                n.saturating_add(walk(Some(s), (s.total(), &s.steps), day, add))
            });
            match day(node) {
                Some(d) => {
                    add(d, total - inner);
                    total
                }
                None => inner,
            }
        }
        walk(None, (self.total(), &self.steps), day, add)
    }

    pub fn series_start(&self) -> Option<NaiveDate> {
        self.start.map(|d| d.date()).or(self.created)
    }

    /// A repetition whose end date has passed.
    pub fn series_over(&self, today: NaiveDate) -> bool {
        self.repeats() && self.end.is_some_and(|e| e.date() < today)
    }

    pub fn occurs_on(&self, day: NaiveDate) -> bool {
        self.cancelled.is_none() && self.scheduled(day)
    }

    /// Cancels, or resumes what was cancelled. Resuming a repeating task does not count
    /// the days it was stopped as missed.
    pub fn toggle_cancelled(&mut self, today: NaiveDate) {
        match self.cancelled.take() {
            Some(_) => self.since = Some(today),
            None => self.cancelled = Some(today),
        }
    }

    /// The task's schedule, whether or not it is cancelled.
    pub fn scheduled(&self, day: NaiveDate) -> bool {
        if self.repeats() {
            return self
                .series_start()
                .is_none_or(|s| day >= s && self.matches(s, day))
                && self.end.is_none_or(|e| day <= e.date())
                && !self.skip.contains(&day);
        }
        match (self.start, self.end) {
            (Some(s), Some(e)) => day >= s.date() && day <= e.date(),
            (Some(d), None) | (None, Some(d)) => day == d.date(),
            (None, None) => false,
        }
    }

    /// Does the day fit the rule of a series that started on `start`?
    fn matches(&self, start: NaiveDate, day: NaiveDate) -> bool {
        let n = i64::from(self.interval.max(1));
        let years = i64::from(day.year() - start.year());
        match self.every {
            Every::Day => (day - start).num_days() % n == 0,
            Every::Week => {
                let mask = match self.weekdays {
                    0 => 1 << start.weekday().num_days_from_monday(),
                    m => m,
                };
                let monday =
                    |d: NaiveDate| d.num_days_from_ce() - d.weekday().num_days_from_monday() as i32;
                mask & (1 << day.weekday().num_days_from_monday()) != 0
                    && i64::from((monday(day) - monday(start)) / 7) % n == 0
            }
            Every::Month => {
                let months = years * 12 + i64::from(day.month()) - i64::from(start.month());
                day.day() == start.day() && months % n == 0
            }
            Every::Year => {
                day.month() == start.month() && day.day() == start.day() && years % n == 0
            }
        }
    }

    /// Minutes (start, end) of this task's line in the week view.
    /// `None` if it does not occur on that day or has no time.
    pub fn segment(&self, day: NaiveDate) -> Option<(u32, u32)> {
        if !self.occurs_on(day) {
            return None;
        }
        let dur = if self.minutes == 0 {
            DEFAULT_MINUTES
        } else {
            self.minutes
        };
        let from = |a: u32| (a, a.saturating_add(dur).min(DAY_END));
        match self.repeat {
            Repeat::At(t) => Some(match self.until.filter(|u| *u > t) {
                Some(u) => (minute_of(t), minute_of(u)),
                None => from(minute_of(t)),
            }),
            Repeat::Anytime => None,
            Repeat::Never => match (self.start, self.end) {
                (Some(s), Some(e)) => {
                    let a = if day == s.date() {
                        minute_of(s.time())
                    } else {
                        0
                    };
                    let b = if day == e.date() {
                        minute_of(e.time())
                    } else {
                        DAY_END
                    };
                    Some((a, b.max(a)))
                }
                (Some(s), None) => Some(from(minute_of(s.time()))),
                (None, Some(e)) => {
                    let b = minute_of(e.time());
                    Some((b.saturating_sub(dur), b))
                }
                (None, None) => None,
            },
        }
    }

    /// Deadline of the next pending occurrence (for sorting and overdue warnings).
    pub fn deadline(&self, now: NaiveDateTime) -> Option<NaiveDateTime> {
        let time = match self.repeat {
            Repeat::Never => return self.end.or(self.start),
            Repeat::At(t) => self.until.filter(|u| *u > t).unwrap_or(t),
            Repeat::Anytime => NaiveTime::from_hms_opt(23, 59, 0)?,
        };
        let today = now.date();
        let mut first = self.series_start().map_or(today, |s| s.max(today));
        if first == today && self.own_done(&[], today) {
            first = today.succ_opt()?;
        }
        // A yearly series on 29 February can wait 8 years; 4000 days are enough.
        let day = first
            .iter_days()
            .take(4000)
            .find(|d| self.occurs_on(*d))
            .unwrap_or(first);
        Some(day.and_time(time))
    }
}

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct Store {
    pub tasks: Vec<Task>,
    /// Colour (0xRRGGBB) of each tag.
    pub tag_colors: BTreeMap<String, u32>,
    pub next_id: u64,
    /// The list is ordered by deadline by default; this groups it by tag instead.
    pub sort_by_tag: bool,
    pub quit_on_blur: bool,
    /// Light theme (the dark one is the default).
    pub light: bool,
    /// Of deleted tasks only the count is kept, per year and per Wrapped ring state
    /// (`stats::STATES`), with none of their content.
    pub deleted: BTreeMap<i32, [u32; 5]>,
}

impl Store {
    pub fn color_of(&self, tag: &str) -> u32 {
        let color = self.tag_colors.get(tag).copied().unwrap_or(PALETTE[0]);
        // Tags created with the old palette move to the new one; hand-picked colours stay.
        OLD_PALETTE
            .iter()
            .find(|(old, _)| *old == color)
            .map_or(color, |&(_, new)| PALETTE[new])
    }

    /// The least used palette colour, for new tags.
    pub fn free_color(&self, also_taken: &[u32]) -> u32 {
        let uses = |c: u32| {
            self.tag_colors
                .keys()
                .filter(|t| self.color_of(t) == c)
                .count()
                + also_taken.iter().filter(|&&v| v == c).count()
        };
        PALETTE
            .into_iter()
            .min_by_key(|&c| uses(c))
            .unwrap_or(PALETTE[0])
    }

    pub fn task(&self, id: u64) -> Option<&Task> {
        self.tasks.iter().find(|t| t.id == id)
    }

    pub fn task_mut(&mut self, id: u64) -> Option<&mut Task> {
        self.tasks.iter_mut().find(|t| t.id == id)
    }

    /// Stores a new task (id 0) or replaces the one with the same id.
    pub fn upsert(&mut self, mut task: Task) -> u64 {
        if task.id == 0 {
            let max = self.tasks.iter().map(|t| t.id).max().unwrap_or(0);
            self.next_id = self.next_id.max(max) + 1;
            task.id = self.next_id;
        }
        task.since.get_or_insert_with(|| now().date());
        let id = task.id;
        match self.task_mut(id) {
            Some(old) => *old = task,
            None => self.tasks.push(task),
        }
        id
    }

    pub fn remove(&mut self, id: u64) -> Option<Task> {
        let i = self.tasks.iter().position(|t| t.id == id)?;
        Some(self.tasks.remove(i))
    }

    /// Tasks older than the history start counting from today.
    /// Returns whether anything changed (and so needs saving).
    pub fn migrate(&mut self, today: NaiveDate) -> bool {
        let mut changed = false;
        for t in self.tasks.iter_mut().filter(|t| t.since.is_none()) {
            t.since = Some(today);
            if t.repeats() && t.done == Some(today) {
                t.history.push(today);
            }
            changed = true;
        }
        changed
    }
}

// ---------------------------------------------------------------- text <-> data

/// "YYYY/MM/DD"; also accepts "DD/MM/YYYY" and "DD/MM" (current year).
pub fn parse_date(s: &str, today: NaiveDate) -> Option<NaiveDate> {
    let parts: Vec<&str> = s.trim().split(['/', '-', '.']).map(str::trim).collect();
    let num = |p: &str| p.parse::<u32>().ok();
    let (y, m, d) = match parts[..] {
        [y, m, d] if y.len() == 4 => (num(y)? as i32, num(m)?, num(d)?),
        [d, m, y] if y.len() == 4 => (num(y)? as i32, num(m)?, num(d)?),
        [d, m] => (today.year(), num(m)?, num(d)?),
        _ => return None,
    };
    NaiveDate::from_ymd_opt(y, m, d)
}

pub fn fmt_date(d: NaiveDate) -> String {
    d.format("%Y/%m/%d").to_string()
}

/// Minutes since midnight as "07h00"; 24h00 only appears as the end of a day.
pub fn fmt_hm(minutes: u32) -> String {
    format!("{:02}h{:02}", minutes / 60, minutes % 60)
}

pub fn fmt_time(t: NaiveTime) -> String {
    fmt_hm(minute_of(t))
}

pub fn parse_time(s: &str) -> Option<NaiveTime> {
    let s = s.trim().to_lowercase();
    let (h, m) = match s.split_once([':', 'h', '.']) {
        Some((h, "")) => (h, "0"),
        Some((h, m)) => (h, m),
        None => (s.as_str(), "0"),
    };
    NaiveTime::from_hms_opt(h.trim().parse().ok()?, m.trim().parse().ok()?, 0)
}

/// "1h30", "2h", "45m", "90", "1:30" -> minutes. Empty = 0.
pub fn parse_minutes(s: &str) -> Option<u32> {
    let s: String = s
        .to_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if s.is_empty() {
        return Some(0);
    }
    let strip = |t: &str| -> String { t.trim_end_matches("min").trim_end_matches('m').to_string() };
    let total = match s.split_once(['h', ':']) {
        Some((h, m)) => {
            let m = strip(m);
            let m: u32 = if m.is_empty() { 0 } else { m.parse().ok()? };
            h.parse::<u32>().ok()?.checked_mul(60)?.checked_add(m)?
        }
        None => strip(&s).parse().ok()?,
    };
    (total <= MAX_MINUTES).then_some(total)
}

pub fn fmt_minutes(m: u32) -> String {
    match (m / 60, m % 60) {
        (0, m) => format!("{m}min"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h{m:02}"),
    }
}

/// Splits "home, #Work" into tags, reusing the spelling of existing ones.
pub fn parse_tags(s: &str, store: &Store) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in s.split([',', ';']) {
        let tag = raw.trim().trim_start_matches('#').trim();
        if tag.is_empty() {
            continue;
        }
        let low = tag.to_lowercase();
        let name = store
            .tag_colors
            .keys()
            .find(|k| k.to_lowercase() == low)
            .cloned()
            .unwrap_or_else(|| tag.to_string());
        if !out.iter().any(|t| t.to_lowercase() == low) {
            out.push(name);
        }
    }
    out
}

// ---------------------------------------------------------------- step tree

/// Levels a step takes up, itself included.
fn height(step: &Step) -> usize {
    1 + step.steps.iter().map(height).max().unwrap_or(0)
}

/// The list that holds the node at `path`, and its position there.
fn siblings<'a>(steps: &'a mut Vec<Step>, path: &[usize]) -> Option<(&'a mut Vec<Step>, usize)> {
    let (&last, parents) = path.split_last()?;
    let mut level = steps;
    for &i in parents {
        level = &mut level.get_mut(i)?.steps;
    }
    Some((level, last))
}

pub fn step_mut<'a>(steps: &'a mut Vec<Step>, path: &[usize]) -> Option<&'a mut Step> {
    let (list, i) = siblings(steps, path)?;
    list.get_mut(i)
}

/// Adds an empty step to the task (empty `parent`) or to another step.
/// Returns the path of the new one, or `None` if it would go past the last level.
pub fn add_step(steps: &mut Vec<Step>, parent: &[usize]) -> Option<Path> {
    if parent.len() >= MAX_DEPTH {
        return None;
    }
    let list = if parent.is_empty() {
        steps
    } else {
        &mut step_mut(steps, parent)?.steps
    };
    list.push(Step {
        created: Some(now().date()),
        ..Step::default()
    });
    let mut path = parent.to_vec();
    path.push(list.len() - 1);
    Some(path)
}

pub fn remove_step(steps: &mut Vec<Step>, path: &[usize]) -> Option<Step> {
    let (list, i) = siblings(steps, path)?;
    (i < list.len()).then(|| list.remove(i))
}

/// Swaps a step with the sibling above (`up`) or below.
pub fn swap_step(steps: &mut Vec<Step>, path: &[usize], up: bool) -> Option<Path> {
    let (list, i) = siblings(steps, path)?;
    let j = if up { i.checked_sub(1)? } else { i + 1 };
    if j >= list.len() {
        return None;
    }
    list.swap(i, j);
    let mut new = path.to_vec();
    *new.last_mut()? = j;
    Some(new)
}

/// Drag: moves the step on row `from` (with its sub-steps) before row `to`,
/// at level `level` (0 = step). The level is adjusted to what makes sense there.
/// Returns `false` if the move is impossible or changes nothing.
pub fn move_step(steps: &mut Vec<Step>, from: usize, to: usize, level: usize) -> bool {
    let paths = paths_of(steps);
    let Some(source) = paths.get(from).cloned() else {
        return false;
    };
    let block = paths.iter().filter(|p| p.starts_with(&source)).count();
    let to = to.min(paths.len());
    // Dropping a step inside itself makes no sense.
    if to > from && to < from + block {
        return false;
    }
    let mut tree = steps.clone();
    let Some(moved) = remove_step(&mut tree, &source) else {
        return false;
    };
    let tall = height(&moved);
    if tall > MAX_DEPTH {
        return false;
    }
    let to = if to > from { to - block } else { to };
    let paths = paths_of(&tree);
    let deepest = to
        .checked_sub(1)
        .map_or(0, |i| paths[i].len())
        .min(MAX_DEPTH - tall);
    let shallowest = paths.get(to).map_or(0, |p| p.len() - 1);
    if shallowest > deepest {
        return false;
    }
    let level = level.clamp(shallowest, deepest);
    // Inserts after the last sibling before `to`, inside the parent at that level.
    let parent: Path = match level {
        0 => Vec::new(),
        _ => paths[to - 1][..level].to_vec(),
    };
    let index = paths[..to]
        .iter()
        .filter(|p| p.len() == level + 1 && p.starts_with(&parent))
        .count();
    let list = if level == 0 {
        &mut tree
    } else {
        match step_mut(&mut tree, &parent) {
            Some(s) => &mut s.steps,
            None => return false,
        }
    };
    list.insert(index.min(list.len()), moved);
    if tree == *steps {
        return false;
    }
    *steps = tree;
    true
}

pub fn paths_of(steps: &[Step]) -> Vec<Path> {
    fn walk(steps: &[Step], prefix: &mut Path, out: &mut Vec<Path>) {
        for (i, s) in steps.iter().enumerate() {
            prefix.push(i);
            out.push(prefix.clone());
            walk(&s.steps, prefix, out);
            prefix.pop();
        }
    }
    let mut out = Vec::new();
    walk(steps, &mut Vec::new(), &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, day).unwrap()
    }
    fn dt(day: u32, h: u32, m: u32) -> NaiveDateTime {
        d(day).and_hms_opt(h, m, 0).unwrap()
    }
    fn step(title: &str, steps: Vec<Step>) -> Step {
        Step {
            title: title.into(),
            steps,
            ..Step::default()
        }
    }
    /// A > (A1 > A1a), A2 ; B
    fn tree() -> Vec<Step> {
        let a1 = step("A1", vec![step("A1a", vec![])]);
        vec![step("A", vec![a1, step("A2", vec![])]), step("B", vec![])]
    }
    fn task_with_steps() -> Task {
        Task {
            steps: tree(),
            ..Task::default()
        }
    }
    /// "A A1 A1a A2 B" with one dot per level.
    fn shape(steps: &[Step]) -> String {
        paths_of(steps)
            .iter()
            .map(|p| {
                let t = Task {
                    steps: steps.to_vec(),
                    ..Task::default()
                };
                format!("{}{}", ".".repeat(p.len() - 1), t.step(p).unwrap().title)
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn adding_and_removing_steps_respects_the_levels() {
        let mut s = tree();
        assert_eq!(add_step(&mut s, &[]), Some(vec![2]));
        assert_eq!(add_step(&mut s, &[1]), Some(vec![1, 0]));
        // A step and five levels of sub-steps: a seventh level does not exist.
        for depth in 3..MAX_DEPTH {
            assert!(add_step(&mut s, &vec![0; depth]).is_some());
        }
        assert_eq!(add_step(&mut s, &[0; MAX_DEPTH]), None);
        assert_eq!(remove_step(&mut s, &[0, 0]).unwrap().title, "A1");
        assert_eq!(remove_step(&mut s, &[9]), None);
    }

    #[test]
    fn dragging_steps() {
        let drag = |from, to, level| {
            let mut s = tree();
            let moved = move_step(&mut s, from, to, level);
            (moved, shape(&s))
        };
        let same = "A .A1 ..A1a .A2 B".to_string();
        // B (row 4) to the top.
        assert_eq!(drag(4, 0, 0), (true, "B A .A1 ..A1a .A2".into()));
        // B becomes a sub-step of A, at the end.
        assert_eq!(drag(4, 4, 1), (true, "A .A1 ..A1a .A2 .B".into()));
        // A2 moves up, before A1.
        assert_eq!(drag(3, 1, 1), (true, "A .A2 .A1 ..A1a B".into()));
        // A1 (with A1a) goes to the end as a step.
        assert_eq!(drag(1, 5, 0), (true, "A .A2 B A1 .A1a".into()));
        // Into itself, or to the same place: nothing changes.
        assert_eq!(drag(0, 2, 1), (false, same.clone()));
        assert_eq!(drag(3, 3, 1), (false, same.clone()));
        // A goes inside B, with everything below it.
        assert_eq!(drag(0, 5, 2), (true, "B .A ..A1 ...A1a ..A2".into()));
        // A step that already takes up every level does not fit inside another one.
        let mut tall = tree();
        for depth in 3..MAX_DEPTH {
            add_step(&mut tall, &vec![0; depth]);
        }
        let rows = paths_of(&tall).len();
        assert!(move_step(&mut tall, 0, rows, 5));
        assert_eq!((tall[0].title.as_str(), tall[1].title.as_str()), ("B", "A"));
        // Dropping in the middle of a branch adopts that branch's level.
        assert_eq!(drag(4, 2, 0), (true, "A .A1 ..B ..A1a .A2".into()));
        // With no valid level (a step with children does not fit there), nothing changes.
        let mut deep = tree();
        for depth in 3..MAX_DEPTH {
            add_step(&mut deep, &vec![0; depth]);
        }
        deep[1].steps.push(step("B1", vec![]));
        let (from, before) = (paths_of(&deep).len() - 2, shape(&deep));
        assert!(!move_step(&mut deep, from, MAX_DEPTH - 1, 1));
        assert_eq!(shape(&deep), before);
    }

    #[test]
    fn swapping_steps() {
        let mut s = tree();
        assert_eq!(swap_step(&mut s, &[1], true), Some(vec![0]));
        assert_eq!(shape(&s), "B A .A1 ..A1a .A2");
        assert_eq!(swap_step(&mut s, &[0], true), None);
        assert_eq!(swap_step(&mut s, &[1], false), None);
    }

    #[test]
    fn checking_parent_covers_children_and_undo_restores() {
        let mut t = task_with_steps();
        t.set_done(&[0, 1], true, d(22)); // A2
        t.set_done(&[], true, d(22));
        assert!(t.is_done(&[0, 0, 0], d(22)));
        t.set_done(&[], false, d(22));
        assert_eq!(t.progress(&[], d(22)), (1, 5));
        assert_eq!(t.progress(&[0], d(22)), (1, 3));
        // Unticking a child reopens its parents.
        t.set_done(&[0], true, d(22));
        t.set_done(&[0, 0, 0], false, d(22));
        assert!(!t.is_done(&[0], d(22)));
    }

    #[test]
    fn completed_steps_take_their_time_off_the_task() {
        let mut t = Task {
            minutes: 600,
            ..task_with_steps()
        };
        t.steps[0].steps[0].minutes = 220; // A1, 3h40
        t.steps[0].steps[0].steps[0].minutes = 60; // A1a
        t.steps[1].minutes = 30; // B
        assert_eq!(t.time(&[], d(22)), (600, 600));
        // A has no estimate: it takes what A1 takes.
        assert_eq!(t.time(&[0], d(22)), (220, 220));
        t.set_done(&[0, 0, 0], true, d(20));
        assert_eq!(t.time(&[], d(22)), (600, 540));
        assert_eq!(t.time(&[0], d(22)), (220, 160));
        t.set_done(&[0, 0], true, d(21));
        assert_eq!(t.time(&[], d(22)), (600, 380));
        assert_eq!(t.time(&[0, 0, 0], d(22)), (60, 0));

        // Each one counts on its own day, and the task only what was left.
        t.set_done(&[], true, d(22));
        let days = |t: &Task| {
            let mut out = Vec::new();
            let all = t.spread(&|s| s.map_or(t.done, |s| s.done), &mut |day, m| {
                out.push((day.day(), m));
            });
            (all, out)
        };
        assert_eq!(days(&t), (600, vec![(20, 60), (21, 160), (22, 380)]));
        // Reopening takes the time back.
        t.set_done(&[0, 0], false, d(22));
        assert_eq!(days(&t), (60, vec![(20, 60)]));
        // Steps that take longer than the task was given are what counts.
        t.minutes = 60;
        assert_eq!(t.total(), 250);
    }

    #[test]
    fn a_task_without_an_estimate_takes_its_interval() {
        let mut t = Task {
            start: Some(dt(1, 9, 0)),
            end: Some(dt(1, 11, 0)),
            ..Task::default()
        };
        assert_eq!(t.total(), 120);
        t.start = Some(dt(1, 0, 0));
        t.end = Some(dt(1, 23, 59));
        assert_eq!(t.total(), 0);
    }

    #[test]
    fn daily_resets_next_day() {
        let mut t = Task {
            repeat: Repeat::At(NaiveTime::from_hms_opt(9, 0, 0).unwrap()),
            start: Some(dt(20, 0, 0)),
            minutes: 15,
            ..Task::default()
        };
        t.set_done(&[], true, d(22));
        assert!(t.is_done(&[], d(22)));
        assert!(!t.is_done(&[], d(23)));
        assert_eq!(t.deadline(dt(22, 12, 0)), Some(dt(23, 9, 0)));
        assert_eq!(t.deadline(dt(23, 8, 0)), Some(dt(23, 9, 0)));
        assert_eq!(t.segment(d(25)), Some((540, 555)));
        assert_eq!(t.segment(d(19)), None);
        // With an end time, the line and the deadline move to that time.
        t.until = NaiveTime::from_hms_opt(11, 0, 0);
        assert_eq!(t.segment(d(25)), Some((540, 660)));
        assert_eq!(t.deadline(dt(23, 8, 0)), Some(dt(23, 11, 0)));
    }

    #[test]
    fn history_follows_ticks_and_cancelling_hides() {
        let mut t = Task {
            repeat: Repeat::Anytime,
            created: Some(d(20)),
            ..task_with_steps()
        };
        t.set_done(&[], true, d(21));
        t.set_done(&[], true, d(22));
        t.set_done(&[], true, d(22));
        assert_eq!(t.history, [d(21), d(22)]);
        t.set_done(&[0, 0], false, d(22)); // reopens today's repetition
        assert_eq!(t.history, [d(21)]);
        t.cancelled = Some(d(22));
        assert!(!t.occurs_on(d(23)) && t.scheduled(d(23)));

        let mut store = Store {
            tasks: vec![Task {
                repeat: Repeat::Anytime,
                done: Some(d(22)),
                ..Task::default()
            }],
            ..Store::default()
        };
        assert!(store.migrate(d(22)));
        assert_eq!(
            (store.tasks[0].since, &store.tasks[0].history[..]),
            (Some(d(22)), &[d(22)][..])
        );
        assert!(!store.migrate(d(23)));
    }

    #[test]
    fn week_segments_span_days() {
        let t = Task {
            start: Some(dt(22, 14, 30)),
            end: Some(dt(24, 10, 0)),
            ..Task::default()
        };
        assert_eq!(t.segment(d(22)), Some((870, 1440)));
        assert_eq!(t.segment(d(23)), Some((0, 1440)));
        assert_eq!(t.segment(d(24)), Some((0, 600)));
        assert_eq!(t.segment(d(25)), None);
    }

    #[test]
    fn parsing() {
        assert_eq!(parse_date("2026/12/24", d(1)), Some(d(24)));
        assert_eq!(parse_date("2026-12-24", d(1)), Some(d(24)));
        assert_eq!(parse_date("24/12", d(1)), Some(d(24)));
        assert_eq!(fmt_date(d(4)), "2026/12/04");
        assert_eq!(fmt_hm(7 * 60), "07h00");
        assert_eq!(fmt_hm(1439), "23h59");
        assert_eq!(parse_time("07h00"), NaiveTime::from_hms_opt(7, 0, 0));
        assert_eq!(parse_date("24/12/2026", d(1)), Some(d(24)));
        assert_eq!(parse_date("31/02/2026", d(1)), None);
        assert_eq!(parse_date("tomorrow", d(1)), None);
        assert_eq!(parse_time("9h30"), NaiveTime::from_hms_opt(9, 30, 0));
        assert_eq!(parse_time("18"), NaiveTime::from_hms_opt(18, 0, 0));
        assert_eq!(parse_time("25:00"), None);
        for (txt, m) in [
            ("1h30", 90),
            ("2h", 120),
            ("45 min", 45),
            ("1:05", 65),
            ("90", 90),
        ] {
            assert_eq!(parse_minutes(txt), Some(m), "{txt}");
        }
        assert_eq!(parse_minutes("a lot"), None);
    }

    #[test]
    fn tags_reuse_spelling() {
        let mut s = Store::default();
        s.tag_colors.insert("Home".into(), PALETTE[0]);
        assert_eq!(parse_tags("home, #Work, HOME,", &s), vec!["Home", "Work"]);
    }
    #[test]
    fn weekly_monthly_yearly_and_old_files() {
        let day = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        let mut t = Task {
            repeat: Repeat::Anytime,
            every: Every::Week,
            interval: 2,
            weekdays: 0b0001_0101, // Mon, Wed, Fri
            created: Some(day(2026, 12, 2)),
            skip: vec![day(2026, 12, 18)],
            ..Task::default()
        };
        let on: Vec<u32> = (1..=31)
            .filter(|&d| t.occurs_on(day(2026, 12, d)))
            .collect();
        assert_eq!(on, [2, 4, 14, 16, 28, 30]);
        t.done = Some(day(2026, 12, 4));
        let now = day(2026, 12, 4).and_hms_opt(12, 0, 0).unwrap();
        assert_eq!(t.deadline(now).unwrap().date(), day(2026, 12, 14));

        t = Task {
            repeat: Repeat::Anytime,
            every: Every::Year,
            created: Some(day(2024, 2, 29)),
            ..Task::default()
        };
        assert_eq!(t.deadline(now).unwrap().date(), day(2028, 2, 29));
        t.every = Every::Month;
        t.created = Some(day(2026, 1, 31));
        assert!(t.occurs_on(day(2026, 3, 31)) && !t.occurs_on(day(2026, 2, 28)));

        let old: Task = serde_json::from_str(r#"{"repeat":{"DailyAt":"09:00:00"}}"#).unwrap();
        assert!(matches!(old.repeat, Repeat::At(_)) && old.every == Every::Day);
        let old: Task = serde_json::from_str(r#"{"repeat":"DailyAnytime"}"#).unwrap();
        assert_eq!(old.repeat, Repeat::Anytime);
    }
}
