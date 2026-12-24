//! Imports calendars (.ics, RFC 5545) and Calma backups (.json).
//! The file comes from outside: everything has limits, and nothing that exists is changed.

use crate::model::{Every, MAX_DEPTH, MAX_MINUTES, Repeat, Step, Store, Task, parse_tags};
use chrono::{Datelike, Days, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta};
use std::collections::BTreeMap;
use std::collections::HashMap;

pub const MAX_BYTES: u64 = 10 * 1024 * 1024;
const MAX_TASKS: usize = 10_000;
const MAX_NAME: usize = 200;
const MAX_TEXT: usize = 4_000;

pub struct Options<'a> {
    pub today: NaiveDate,
    /// Also bring in past events (they arrive as completed).
    pub past: bool,
    /// IANA name of this computer's time zone.
    pub zone: Option<&'a str>,
    pub to_local: &'a dyn Fn(NaiveDateTime) -> NaiveDateTime,
}

#[derive(Default, Debug, PartialEq)]
pub struct Report {
    pub added: usize,
    pub existing: usize,
    pub past: usize,
    /// Repetitions that Calma cannot reproduce: imported once.
    pub once: usize,
    /// Unknown time zones: the time was kept as written.
    pub zones: usize,
    /// The backup carried a count of deleted tasks that was not merged.
    pub counts_left_out: bool,
}

// ---------------------------------------------------------------- text

#[derive(Clone)]
struct Prop {
    params: String,
    value: String,
}

type Component = (bool, HashMap<String, Vec<Prop>>);

/// Joins folded lines and separates VEVENT and VTODO (VALARM and others are ignored).
fn components(text: &str) -> Vec<Component> {
    let mut lines: Vec<String> = Vec::new();
    for raw in text.lines() {
        match (raw.strip_prefix([' ', '\t']), lines.last_mut()) {
            (Some(rest), Some(last)) => last.push_str(rest),
            _ => lines.push(raw.to_string()),
        }
    }
    let (mut out, mut stack) = (Vec::new(), Vec::<String>::new());
    let mut current: HashMap<String, Vec<Prop>> = HashMap::new();
    for line in &lines {
        let Some((head, value)) = split_unquoted(line, ':') else {
            continue;
        };
        let (name, params) = split_unquoted(head, ';').unwrap_or((head, ""));
        let name = name.to_ascii_uppercase();
        match name.as_str() {
            "BEGIN" => stack.push(value.trim().to_ascii_uppercase()),
            "END" => {
                let ended = stack.pop();
                if let Some(kind @ ("VEVENT" | "VTODO")) = ended.as_deref() {
                    out.push((kind == "VTODO", std::mem::take(&mut current)));
                }
            }
            _ => {
                if let Some("VEVENT" | "VTODO") = stack.last().map(String::as_str) {
                    current.entry(name).or_default().push(Prop {
                        params: params.to_string(),
                        value: value.to_string(),
                    });
                }
            }
        }
    }
    out
}

fn split_unquoted(s: &str, at: char) -> Option<(&str, &str)> {
    let mut quoted = false;
    for (i, c) in s.char_indices() {
        if c == '"' {
            quoted = !quoted;
        } else if c == at && !quoted {
            return Some((&s[..i], &s[i + 1..]));
        }
    }
    None
}

/// Undoes escapes; `list` splits at commas that are not escaped.
fn unescape(s: &str, list: bool) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('n' | 'N') => out.last_mut().into_iter().for_each(|w| w.push('\n')),
                Some(c) => out.last_mut().into_iter().for_each(|w| w.push(c)),
                None => {}
            },
            ',' if list => out.push(String::new()),
            c => out.last_mut().into_iter().for_each(|w| w.push(c)),
        }
    }
    out
}

fn clip(s: &str, max: usize) -> String {
    s.trim()
        .chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .take(max)
        .collect()
}

// ---------------------------------------------------------------- dates

#[derive(Clone, Copy)]
enum When {
    Day(NaiveDate),
    /// Local time, and by how many days the time zone conversion moved it.
    Time(NaiveDateTime, i64),
}

impl When {
    fn date(self) -> NaiveDate {
        match self {
            When::Day(d) => d,
            When::Time(t, _) => t.date(),
        }
    }
}

fn when(value: &str, params: &str, o: &Options, unknown: &mut bool) -> Option<When> {
    let value = value.trim();
    let date = |s: &str| NaiveDate::parse_from_str(s, "%Y%m%d").ok();
    let Some((day, time)) = value.split_once('T') else {
        return date(value).map(When::Day).filter(|w| sane(w.date()));
    };
    let utc = time.ends_with('Z');
    let time = NaiveTime::parse_from_str(time.trim_end_matches('Z'), "%H%M%S").ok()?;
    let wall = date(day).filter(|d| sane(*d))?.and_time(time);
    let tzid = params
        .split(';')
        .find_map(|p| p.strip_prefix("TZID="))
        .map(|t| t.trim_matches('"').trim_start_matches('/'));
    let local = match tzid {
        _ if utc => (o.to_local)(wall),
        Some(name) if Some(name) != o.zone => match name.parse::<chrono_tz::Tz>() {
            Ok(tz) => wall
                .and_local_timezone(tz)
                .earliest()
                .map_or(wall, |t| (o.to_local)(t.naive_utc())),
            Err(_) => {
                *unknown = true;
                wall
            }
        },
        _ => wall,
    };
    Some(When::Time(local, (local.date() - wall.date()).num_days()))
}

/// Years outside this range mean a broken file (and would cause enormous calculations).
fn sane(d: NaiveDate) -> bool {
    (1900..=2200).contains(&d.year())
}

/// "P1DT2H30M", "P2W".
fn duration(s: &str) -> Option<TimeDelta> {
    let mut minutes: i64 = 0;
    let mut n: i64 = 0;
    for c in s.trim().trim_start_matches('+').strip_prefix('P')?.chars() {
        let unit = match c {
            '0'..='9' => {
                n = n.checked_mul(10)?.checked_add(i64::from(c as u8 - b'0'))?;
                continue;
            }
            'W' => 7 * 1440,
            'D' => 1440,
            'H' => 60,
            'M' => 1,
            'T' | 'S' => 0,
            _ => return None,
        };
        minutes = minutes.checked_add(n.checked_mul(unit)?)?;
        n = 0;
    }
    (minutes <= 366 * 1440).then(|| TimeDelta::minutes(minutes))
}

// ---------------------------------------------------------------- repetition

const WEEKDAYS: [&str; 7] = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];

struct Rule {
    every: Every,
    interval: u32,
    weekdays: u8,
    until: Option<When>,
    count: Option<u32>,
}

/// `None`: a rule that Calma cannot follow exactly.
fn rule(text: &str, start: NaiveDate, o: &Options) -> Option<Rule> {
    let mut r = Rule {
        every: Every::Day,
        interval: 1,
        weekdays: 0,
        until: None,
        count: None,
    };
    let mut freq = "";
    let mut days: Option<u8> = None;
    for part in text.trim().split(';').filter(|p| !p.is_empty()) {
        let (key, value) = part.split_once('=')?;
        match key {
            "FREQ" => freq = value,
            "INTERVAL" => r.interval = value.parse().ok().filter(|n| (1..=1000).contains(n))?,
            "COUNT" => r.count = Some(value.parse().ok().filter(|n| (1..=5000).contains(n))?),
            "UNTIL" => r.until = Some(when(value, "", o, &mut false)?),
            "WKST" => {}
            "BYDAY" => {
                let mut mask = 0;
                for day in value.split(',') {
                    mask |= 1 << WEEKDAYS.iter().position(|w| *w == day)?;
                }
                days = Some(mask);
            }
            // Redundant when they repeat the start day (Google sends them).
            "BYMONTHDAY" if value.parse() == Ok(start.day()) => {}
            "BYMONTH" if value.parse() == Ok(start.month()) => {}
            _ => return None,
        }
    }
    r.every = match freq {
        "DAILY" => Every::Day,
        "WEEKLY" => Every::Week,
        "MONTHLY" => Every::Month,
        "YEARLY" => Every::Year,
        _ => return None,
    };
    match (r.every, days) {
        (_, None) => {}
        (Every::Week, Some(mask)) => r.weekdays = mask,
        // "Daily, on these days only" is the same as weekly.
        (Every::Day, Some(mask)) if r.interval == 1 => {
            r.every = Every::Week;
            r.weekdays = mask;
        }
        _ => return None,
    }
    Some(r)
}

fn rotate(mask: u8, days: i64) -> u8 {
    let n = days.rem_euclid(7) as u32;
    ((u16::from(mask) << n | u16::from(mask) >> (7 - n)) & 0x7f) as u8
}

// ---------------------------------------------------------------- .ics

fn first<'a>(c: &'a Component, name: &str) -> Option<&'a Prop> {
    c.1.get(name).and_then(|v| v.first())
}

fn text(c: &Component, name: &str) -> String {
    first(c, name).map_or_else(String::new, |p| unescape(&p.value, false).remove(0))
}

struct Found {
    task: Task,
    past: bool,
}

fn convert(c: &Component, store: &Store, o: &Options, report: &mut Report) -> Option<Found> {
    let (todo, _) = *c;
    let status = text(c, "STATUS").to_ascii_uppercase();
    if status == "CANCELLED" {
        return None;
    }
    let mut unknown = false;
    let mut time =
        |name: &str| first(c, name).and_then(|p| when(&p.value, &p.params, o, &mut unknown));
    let start = time("DTSTART");
    let mut end = time(if todo { "DUE" } else { "DTEND" });
    let completed = time("COMPLETED");
    if let (None, Some(from), Some(d)) = (end, start, first(c, "DURATION")) {
        end = duration(&d.value).and_then(|d| match from {
            When::Day(day) => day
                .checked_add_days(Days::new(d.num_days().max(0) as u64))
                .map(When::Day),
            When::Time(t, s) => t.checked_add_signed(d).map(|t| When::Time(t, s)),
        });
    }
    report.zones += usize::from(unknown);

    let mut name = clip(&text(c, "SUMMARY").replace('\n', " "), MAX_NAME);
    let ticked = name.starts_with('✓');
    if ticked {
        name = name.trim_start_matches('✓').trim_start().to_string();
    }
    if name.is_empty() {
        name = "(untitled)".into();
    }
    let tags: Vec<String> =
        c.1.get("CATEGORIES")
            .into_iter()
            .flatten()
            .flat_map(|p| unescape(&p.value, true))
            // Calma separates tags with commas, so a tag cannot contain one.
            .map(|t| {
                let t = t.replace([',', ';'], " ");
                clip(&t.split_whitespace().collect::<Vec<_>>().join(" "), 40)
            })
            .take(10)
            .collect();
    let mut task = Task {
        name,
        desc: clip(&text(c, "DESCRIPTION"), MAX_TEXT),
        tags: parse_tags(&tags.join(","), store),
        uid: clip(&text(c, "UID"), 300),
        created: Some(o.today),
        ..Task::default()
    };

    let midnight = NaiveTime::MIN;
    let last = NaiveTime::from_hms_opt(23, 59, 0).unwrap_or(midnight);
    let recurring = first(c, "RRULE").and_then(|p| {
        let from = start?;
        let found = rule(&p.value, from.date(), o);
        if found.is_none() {
            report.once += 1;
        }
        found
    });

    if let (Some(r), Some(from)) = (recurring, start) {
        task.every = r.every;
        task.interval = r.interval;
        match from {
            When::Day(day) => {
                task.repeat = Repeat::Anytime;
                task.weekdays = r.weekdays;
                task.start = Some(day.and_time(midnight));
            }
            When::Time(t, shift) => {
                task.repeat = Repeat::At(t.time());
                task.weekdays = rotate(r.weekdays, shift);
                task.start = Some(t);
                match end {
                    Some(When::Time(e, _)) if e.date() == t.date() && e > t => {
                        task.until = Some(e.time());
                    }
                    Some(When::Time(e, _)) if e > t => {
                        task.minutes = (e - t).num_minutes().min(1440) as u32;
                    }
                    _ => {}
                }
            }
        }
        for p in c.1.get("EXDATE").into_iter().flatten() {
            for value in p.value.split(',').take(1000) {
                if let Some(w) = when(value, &p.params, o, &mut false) {
                    task.skip.push(w.date());
                }
            }
        }
        let mut until = r.until.map(When::date);
        if let Some(count) = r.count {
            // The RFC count includes excluded dates.
            let skip = std::mem::take(&mut task.skip);
            until = from
                .date()
                .iter_days()
                .take(366 * 100)
                .filter(|d| task.occurs_on(*d))
                .nth(count as usize - 1);
            task.skip = skip;
        }
        task.end = until.map(|d| d.and_time(last));
    } else {
        match start {
            Some(When::Day(day)) => {
                // For an all-day event, DTEND is the day after the last one.
                let until = match end {
                    Some(When::Day(e)) if !todo => e.pred_opt().filter(|e| *e >= day),
                    Some(e) => Some(e.date()).filter(|e| *e >= day),
                    None => None,
                };
                task.start = Some(day.and_time(midnight));
                task.end = Some(until.unwrap_or(day).and_time(last));
            }
            Some(When::Time(t, _)) => {
                task.start = Some(t);
                task.end = match end {
                    Some(When::Time(e, _)) if e > t => Some(e),
                    Some(When::Day(e)) if e >= t.date() => Some(e.and_time(last)),
                    _ => None,
                };
            }
            None => {
                task.end = end.map(|e| match e {
                    When::Day(d) => d.and_time(last),
                    When::Time(t, _) => t,
                });
            }
        }
    }

    let over = task
        .end
        .or(task.start)
        .map(|e| e.date())
        .filter(|d| *d < o.today);
    let finished = ticked || completed.is_some() || status == "COMPLETED";
    // An overdue task (VTODO) is still to be done; a past event is not.
    let past = if task.repeats() {
        task.series_over(o.today)
    } else {
        over.is_some() && (!todo || finished)
    };
    if !task.repeats() && (finished || past) {
        task.done = Some(completed.map(When::date).or(over).unwrap_or(o.today));
    }
    Some(Found { task, past })
}

pub fn ics(store: &mut Store, input: &str, o: &Options) -> Result<Report, String> {
    let input = input.trim_start_matches('\u{feff}');
    if !input
        .trim_start()
        .to_ascii_uppercase()
        .starts_with("BEGIN:VCALENDAR")
    {
        return Err("This is not an .ics calendar.".into());
    }
    let all = components(input);
    if all.len() > MAX_TASKS {
        return Err(format!(
            "The file has more than {MAX_TASKS} events. Split it into smaller files."
        ));
    }
    let mut report = Report::default();
    // Series first, then the exceptions (RECURRENCE-ID) that change them.
    let (changes, series): (Vec<_>, Vec<_>) = all
        .iter()
        .partition(|c| first(c, "RECURRENCE-ID").is_some());
    let mut found: Vec<Found> = series
        .into_iter()
        .filter_map(|c| convert(c, store, o, &mut report))
        .collect();
    for c in changes {
        let Some(p) = first(c, "RECURRENCE-ID") else {
            continue;
        };
        let uid = clip(&text(c, "UID"), 300);
        if let Some(day) = when(&p.value, &p.params, o, &mut false)
            && let Some(master) = found
                .iter_mut()
                .find(|f| f.task.uid == uid && f.task.repeats())
        {
            master.task.skip.push(day.date());
        }
        if let Some(mut one) = convert(c, store, o, &mut report) {
            one.task.uid = clip(&format!("{uid}#{}", p.value), 300);
            found.push(one);
        }
    }
    for f in found {
        if f.past && !o.past {
            report.past += 1;
        } else {
            add(store, f.task, &mut report);
        }
    }
    Ok(report)
}

// ---------------------------------------------------------------- merging

fn same(a: &Task, b: &Task) -> bool {
    let ours = || b.uid == format!("calma-{}@app.calma.todo", a.id) && a.name == b.name;
    if !b.uid.is_empty() {
        return a.uid == b.uid || ours();
    }
    (&a.name, a.created, a.start, a.end, a.repeat) == (&b.name, b.created, b.start, b.end, b.repeat)
}

/// Adds it unless it already exists. Never changes what is already here.
fn add(store: &mut Store, mut task: Task, report: &mut Report) {
    if store.tasks.iter().any(|t| same(t, &task)) {
        report.existing += 1;
        return;
    }
    for tag in &task.tags {
        if !store.tag_colors.contains_key(tag) {
            let color = store.free_color(&[]);
            store.tag_colors.insert(tag.clone(), color);
        }
    }
    task.id = 0;
    store.upsert(task);
    report.added += 1;
}

fn tidy(steps: &mut Vec<Step>, level: usize) {
    if level >= MAX_DEPTH {
        steps.clear();
    }
    steps.truncate(500);
    for s in steps {
        s.title = clip(&s.title, MAX_NAME);
        tidy(&mut s.steps, level + 1);
    }
}

fn limit_time(steps: &mut [Step]) {
    for s in steps {
        s.minutes = s.minutes.min(MAX_MINUTES);
        limit_time(&mut s.steps);
    }
}

fn counts(mut deleted: BTreeMap<i32, [u32; 5]>) -> BTreeMap<i32, [u32; 5]> {
    deleted.retain(|year, _| (1900..=2200).contains(year));
    for n in deleted.values_mut().flatten() {
        *n = (*n).min(1_000_000);
    }
    deleted
}

fn too_big(steps: &[Step], level: usize) -> bool {
    !steps.is_empty()
        && (level >= MAX_DEPTH
            || steps.len() > 500
            || steps.iter().any(|s| too_big(&s.steps, level + 1)))
}

/// A Calma backup that replaces what is in `here`. Unlike merging, it neither
/// truncates nor skips anything: if something is unusable, the whole file is refused.
/// This device's preferences stay as they are.
pub fn copy(input: &str, here: &Store, today: NaiveDate) -> Result<Store, String> {
    let bad = "This is not a Calma backup. Nothing was changed.";
    let value: serde_json::Value =
        serde_json::from_str(input.trim_start_matches('\u{feff}')).map_err(|_| bad)?;
    // Any JSON object reads as an empty backup, so it must contain the list.
    if !value.get("tasks").is_some_and(serde_json::Value::is_array) {
        return Err(bad.into());
    }
    let mut new: Store = serde_json::from_value(value).map_err(|_| bad)?;
    let mut ids = std::collections::HashSet::new();
    let fine = new.tasks.len() <= MAX_TASKS
        && new.tasks.iter().all(|t| {
            t.id != 0
                && ids.insert(t.id)
                && !t.name.trim().is_empty()
                && [t.start, t.end].iter().flatten().all(|d| sane(d.date()))
                && !too_big(&t.steps, 0)
        });
    if !fine {
        return Err(
            "The file contains tasks that Calma cannot accept. Nothing was changed.".into(),
        );
    }
    for t in &mut new.tasks {
        t.interval = t.interval.min(1000);
        t.minutes = t.minutes.min(MAX_MINUTES);
        limit_time(&mut t.steps);
    }
    for color in new.tag_colors.values_mut() {
        *color &= 0xff_ffff;
    }
    new.deleted = counts(new.deleted);
    new.next_id = new.next_id.max(ids.into_iter().max().unwrap_or(0));
    new.migrate(today);
    (new.light, new.quit_on_blur, new.sort_by_tag) =
        (here.light, here.quit_on_blur, here.sort_by_tag);
    Ok(new)
}

/// A backup exported by Calma.
pub fn json(store: &mut Store, input: &str) -> Result<Report, String> {
    let other: Store = serde_json::from_str(input.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("This is not a Calma backup: {e}"))?;
    if other.tasks.len() > MAX_TASKS {
        return Err(format!("The file has more than {MAX_TASKS} tasks."));
    }
    for (tag, color) in other.tag_colors {
        store
            .tag_colors
            .entry(clip(&tag, 40))
            .or_insert(color & 0xff_ffff);
    }
    let mut report = Report::default();
    // The count of deleted tasks only makes sense with the tasks it came from: added
    // to the tasks here, one deleted elsewhere would count twice. It is therefore only
    // imported into an empty app; otherwise there is "Replace all".
    if store.tasks.is_empty() && store.deleted.is_empty() {
        store.deleted = counts(other.deleted);
    } else {
        report.counts_left_out = !other.deleted.is_empty() && other.deleted != store.deleted;
    }
    for mut t in other.tasks {
        t.name = clip(&t.name, MAX_NAME);
        if t.name.is_empty() {
            continue;
        }
        t.desc = clip(&t.desc, MAX_TEXT);
        t.tags = t.tags.iter().take(10).map(|t| clip(t, 40)).collect();
        t.interval = t.interval.min(1000);
        t.minutes = t.minutes.min(MAX_MINUTES);
        t.skip.truncate(5000);
        t.history.truncate(5000);
        t.uid = clip(&t.uid, 300);
        if [t.start, t.end].iter().flatten().any(|d| !sane(d.date())) {
            continue;
        }
        tidy(&mut t.steps, 0);
        limit_time(&mut t.steps);
        add(store, t, &mut report);
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, d).unwrap()
    }

    const SAMPLE: &str = "\u{feff}BEGIN:VCALENDAR\r\nVERSION:2.0\r\n\
BEGIN:VTIMEZONE\r\nTZID:Europe/Lisbon\r\nEND:VTIMEZONE\r\n\
BEGIN:VEVENT\r\nUID:a@x\r\nSUMMARY:Café meeting\\, product te\r\n am\r\n\
DESCRIPTION:line 1\\nline 2\r\nCATEGORIES:Work,House\\, garden\r\n\
DTSTART;TZID=Europe/Lisbon:20261207T093000\r\nDTEND;TZID=Europe/Lisbon:20261207T103000\r\n\
RRULE:FREQ=WEEKLY;BYDAY=MO,WE;UNTIL=20261231T235959Z\r\nEXDATE;TZID=Europe/Lisbon:20261214T093000\r\n\
BEGIN:VALARM\r\nDESCRIPTION:alarm\r\nSUMMARY:alarm\r\nEND:VALARM\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:a@x\r\nRECURRENCE-ID;TZID=Europe/Lisbon:20261216T093000\r\nSUMMARY:Moved\r\n\
DTSTART;TZID=Europe/Lisbon:20261217T093000\r\nDURATION:PT45M\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:b@x\r\nSUMMARY:Ana's birthday\r\nDTSTART;VALUE=DATE:19900301\r\nRRULE:FREQ=YEARLY;BYMONTH=3\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:c@x\r\nSUMMARY:Fair\r\nDTSTART;VALUE=DATE:20261228\r\nDTEND;VALUE=DATE:20261231\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:d@x\r\nSUMMARY:Gone\r\nDTSTART:20261201T100000Z\r\nDTEND:20261201T110000Z\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:e@x\r\nSUMMARY:Call\r\nDTSTART;TZID=America/New_York:20261229T200000\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:f@x\r\nSUMMARY:Last Sunday\r\nDTSTART:20261227T100000\r\nRRULE:FREQ=MONTHLY;BYDAY=-1SU\r\nEND:VEVENT\r\n\
BEGIN:VTODO\r\nUID:g@x\r\nSUMMARY:Pay\r\nDUE:20261201T180000\r\nEND:VTODO\r\n\
BEGIN:VEVENT\r\nUID:h@x\r\nSUMMARY:Cancelled\r\nSTATUS:CANCELLED\r\nDTSTART:20261229T100000\r\nEND:VEVENT\r\n\
END:VCALENDAR\r\n";

    #[test]
    fn a_deleted_task_is_never_counted_twice() {
        let now = day(12, 23).and_hms_opt(12, 0, 0).unwrap();
        let mut here = Store::default();
        here.upsert(Task {
            name: "x".into(),
            created: Some(day(12, 1)),
            done: Some(day(12, 2)),
            ..Task::default()
        });
        // The other device had the same task and deleted it.
        let mut there = here.clone();
        crate::stats::delete(&mut there, 1, now);
        json(&mut here, &serde_json::to_string(&there).unwrap()).unwrap();
        let hidden = Default::default();
        let live: usize = crate::stats::year(&here, 2026, now, &hidden)
            .states
            .iter()
            .sum();
        let gone: u32 = here.deleted.get(&2026).map_or(0, |c| c.iter().sum());
        assert_eq!(live + gone as usize, 1);
    }

    #[test]
    fn importing_a_copy_twice_does_not_double_the_deleted() {
        let mut store = Store::default();
        let copy = r#"{"deleted":{"2026":[3,2,0,0,1]},"tasks":[]}"#;
        json(&mut store, copy).unwrap();
        json(&mut store, copy).unwrap();
        assert_eq!(store.deleted[&2026], [3, 2, 0, 0, 1]);
        // With data already here, the file's count is not mixed with ours.
        store.deleted.insert(2026, [1, 5, 0, 0, 0]);
        assert!(json(&mut store, copy).unwrap().counts_left_out);
        assert_eq!(store.deleted[&2026], [1, 5, 0, 0, 0]);
    }

    #[test]
    fn replacing_gives_an_exact_copy_or_changes_nothing() {
        let mut here = Store {
            light: true,
            ..Store::default()
        };
        here.upsert(Task {
            name: "from here".into(),
            ..Task::default()
        });
        here.deleted.insert(2026, [9, 9, 9, 9, 9]);
        let mut there = Store::default();
        there.upsert(Task {
            name: "from there".into(),
            desc: "x".repeat(MAX_TEXT + 1),
            ..Task::default()
        });
        there.deleted.insert(2026, [1, 2, 0, 0, 0]);
        let file = serde_json::to_string(&there).unwrap();
        let new = copy(&file, &here, day(12, 23)).unwrap();
        let tasks = |s: &Store| serde_json::to_value(&s.tasks).unwrap();
        assert_eq!(tasks(&new), tasks(&there));
        assert_eq!(new.deleted, there.deleted);
        assert!(new.light);
        for bad in [
            "{}",
            "[]",
            r#"{"name":"something else"}"#,
            r#"{"tasks":[{"id":1,"name":""}]}"#,
            r#"{"tasks":[{"id":1,"name":"a"},{"id":1,"name":"b"}]}"#,
        ] {
            assert!(copy(bad, &here, day(12, 23)).is_err(), "{bad}");
        }
    }

    #[test]
    fn imports_a_calendar_without_touching_what_is_there() {
        // A pretend time zone equal to UTC.
        let o = Options {
            today: day(12, 15),
            past: false,
            zone: Some("Europe/Lisbon"),
            to_local: &|utc| utc,
        };
        let mut store = Store::default();
        let report = ics(&mut store, SAMPLE, &o).unwrap();
        let expected = Report {
            added: 7,
            past: 1,
            once: 1,
            ..Report::default()
        };
        assert_eq!(report, expected);
        let get = |n: &str| store.tasks.iter().find(|t| t.name.starts_with(n)).unwrap();

        let meeting = get("Café");
        assert_eq!(meeting.name, "Café meeting, product team");
        assert_eq!(meeting.desc, "line 1\nline 2");
        assert_eq!(meeting.tags, ["Work", "House garden"]);
        assert_eq!((meeting.every, meeting.weekdays), (Every::Week, 0b101));
        // The 14th was removed by EXDATE; the 16th was moved to the 17th.
        let on: Vec<u32> = (1..=31)
            .filter(|&d| meeting.occurs_on(day(12, d)))
            .collect();
        assert_eq!(on, [7, 9, 21, 23, 28, 30]);
        assert_eq!(meeting.segment(day(12, 23)), Some((570, 630)));
        assert_eq!(get("Moved").segment(day(12, 17)), Some((570, 615)));

        let birthday = get("Ana");
        assert_eq!(
            (birthday.repeat, birthday.every),
            (Repeat::Anytime, Every::Year)
        );
        assert!(birthday.occurs_on(NaiveDate::from_ymd_opt(2027, 3, 1).unwrap()));
        assert_eq!(get("Fair").end.unwrap().date(), day(12, 30));
        // 20h00 in New York = 01h00 UTC on the next day.
        assert_eq!(get("Call").start, day(12, 30).and_hms_opt(1, 0, 0));
        assert_eq!(get("Last").repeat, Repeat::Never);
        assert_eq!(get("Pay").done, None); // overdue, but still to be done

        // Again: nothing is duplicated. With past events included, the missing one arrives as done.
        let again = ics(&mut store, SAMPLE, &Options { past: true, ..o }).unwrap();
        assert_eq!((again.added, again.existing), (1, 7));
        let gone = store.tasks.iter().find(|t| t.name == "Gone").unwrap();
        assert_eq!(gone.done, Some(day(12, 1)));
    }

    #[test]
    fn refuses_what_is_not_a_calendar_and_limits_copies() {
        let o = Options {
            today: day(12, 23),
            past: false,
            zone: None,
            to_local: &|utc| utc,
        };
        let mut store = Store::default();
        assert!(ics(&mut store, "hello", &o).is_err());
        assert!(json(&mut store, "[1]").is_err());

        // One level more than there is, and a time that no step can have.
        let mut steps = String::from("[]");
        for level in 0..=MAX_DEPTH {
            steps = format!(r#"[{{"title":"{level}","minutes":4000000000,"steps":{steps}}}]"#);
        }
        let deep = &format!(
            r#"{{"tasks":[{{"id":7,"name":"X","created":"2026-12-01","steps":{steps}}}],"tag_colors":{{"a":4294967295}}}}"#
        );
        assert_eq!(json(&mut store, deep).unwrap().added, 1);
        assert_eq!(json(&mut store, deep).unwrap().existing, 1);
        assert_eq!(store.tasks[0].step_paths().len(), MAX_DEPTH);
        assert_eq!(store.tasks[0].total(), MAX_MINUTES);
        assert_eq!(store.tag_colors["a"], 0xff_ffff);
    }

    #[test]
    fn reads_back_our_own_export() {
        let at = NaiveTime::from_hms_opt(7, 30, 0).unwrap();
        let store = Store {
            tasks: vec![Task {
                id: 4,
                name: "Gym".into(),
                tags: vec!["Health".into()],
                repeat: Repeat::At(at),
                until: NaiveTime::from_hms_opt(8, 30, 0),
                every: Every::Week,
                interval: 2,
                weekdays: 0b10010,
                skip: vec![day(12, 29)],
                start: Some(day(12, 25).and_time(at)),
                ..Task::default()
            }],
            ..Store::default()
        };
        let zone = crate::ics::Zone {
            name: None,
            to_utc: |t| t,
        };
        let now = day(12, 23).and_hms_opt(10, 0, 0).unwrap();
        let (out, ..) = crate::ics::export(&store, now, &zone);
        let o = Options {
            today: day(12, 23),
            past: false,
            zone: None,
            to_local: &|utc| utc,
        };
        let mut back = Store::default();
        assert_eq!(ics(&mut back, &out, &o).unwrap().added, 1);
        let (a, b) = (&store.tasks[0], &back.tasks[0]);
        for d in day(12, 20).iter_days().take(60) {
            assert_eq!((a.segment(d), d), (b.segment(d), d));
        }
        // Importing into the same place does not duplicate.
        let mut here = store.clone();
        assert_eq!(ics(&mut here, &out, &o).unwrap().existing, 1);
    }
}
