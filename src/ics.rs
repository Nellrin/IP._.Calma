//! Export to iCalendar (.ics), which online calendars can import.

use crate::model::{DEFAULT_MINUTES, Every, Repeat, Step, Store, Task};
use chrono::{Days, NaiveDate, NaiveDateTime, TimeDelta};

const STAMP: &str = "%Y%m%dT%H%M%S";
const DAY: &str = "%Y%m%d";

pub struct Zone {
    pub name: Option<String>,
    pub to_utc: fn(NaiveDateTime) -> NaiveDateTime,
}

/// The file, the number of tasks in it and the number left out for having no date.
/// `zone` is the IANA name of the time zone of the stored times ("Europe/Lisbon").
/// Without it they are written as floating times, read by each calendar in its own zone.
/// shortcut: no VTIMEZONE block (Google and others know the IANA names);
/// add one if a calendar rejects the file.
pub fn export(store: &Store, utc: NaiveDateTime, zone: &Zone) -> (String, usize, usize) {
    let mut out = String::new();
    for line in ["BEGIN:VCALENDAR", "VERSION:2.0", "PRODID:-//Calma//EN"] {
        push(&mut out, line);
    }
    if let Some(name) = &zone.name {
        push(&mut out, &format!("X-WR-TIMEZONE:{name}"));
    }
    let (mut kept, mut skipped) = (0, 0);
    for task in store.tasks.iter().filter(|t| t.cancelled.is_none()) {
        let Some(when) = when(task, utc.date(), zone) else {
            skipped += 1;
            continue;
        };
        kept += 1;
        let done = !task.repeats() && task.done.is_some();
        let mut desc = task.desc.clone();
        steps(&mut desc, &task.steps, 0, done, task.repeats());

        push(&mut out, "BEGIN:VEVENT");
        // An imported event keeps its UID, so that the source calendar recognises it.
        match task
            .uid
            .split('#')
            .next()
            .filter(|u| !u.is_empty() && !task.uid.contains('#'))
        {
            Some(uid) => push(&mut out, &format!("UID:{}", escape(uid))),
            None => push(&mut out, &format!("UID:calma-{}@app.calma.todo", task.id)),
        }
        push(&mut out, &format!("DTSTAMP:{}Z", utc.format(STAMP)));
        let mark = if done { "✓ " } else { "" };
        push(&mut out, &format!("SUMMARY:{mark}{}", escape(&task.name)));
        if !desc.is_empty() {
            push(&mut out, &format!("DESCRIPTION:{}", escape(desc.trim())));
        }
        if !task.tags.is_empty() {
            let tags: Vec<String> = task.tags.iter().map(|t| escape(t)).collect();
            push(&mut out, &format!("CATEGORIES:{}", tags.join(",")));
        }
        for line in when {
            push(&mut out, &line);
        }
        push(&mut out, "END:VEVENT");
    }
    push(&mut out, "END:VCALENDAR");
    (out, kept, skipped)
}

/// Start, end and repetition. A repetition is a rule, never one copy per day.
fn when(t: &Task, today: NaiveDate, zone: &Zone) -> Option<Vec<String>> {
    let length = TimeDelta::minutes(i64::from(match t.minutes {
        0 => DEFAULT_MINUTES,
        m => m,
    }));
    let tzid = match &zone.name {
        Some(name) => format!(";TZID={name}"),
        None => String::new(),
    };
    let timed = |start: NaiveDateTime, end: NaiveDateTime| {
        vec![
            format!("DTSTART{tzid}:{}", start.format(STAMP)),
            format!("DTEND{tzid}:{}", end.format(STAMP)),
        ]
    };
    // The DTSTART of a series must be one of the dates on which it occurs.
    let series = t.series_start().unwrap_or(today);
    let first = if t.repeats() {
        let mut bare = t.clone();
        (bare.skip, bare.end) = (Vec::new(), None);
        series
            .iter_days()
            .take(4000)
            .find(|d| bare.occurs_on(*d))
            .unwrap_or(series)
    } else {
        series
    };
    let rule = |until: Option<String>| {
        let freq = match t.every {
            Every::Day => "DAILY",
            Every::Week => "WEEKLY",
            Every::Month => "MONTHLY",
            Every::Year => "YEARLY",
        };
        let mut rule = format!("RRULE:FREQ={freq}");
        if t.interval > 1 {
            rule += &format!(";INTERVAL={}", t.interval);
        }
        if t.every == Every::Week && t.weekdays != 0 {
            let days: Vec<&str> = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"]
                .into_iter()
                .enumerate()
                .filter(|(i, _)| t.weekdays & (1 << i) != 0)
                .map(|(_, d)| d)
                .collect();
            rule += &format!(";BYDAY={}", days.join(","));
        }
        if let Some(until) = until {
            rule += &format!(";UNTIL={until}");
        }
        rule
    };
    Some(match t.repeat {
        Repeat::At(at) => {
            let start = first.and_time(at);
            let end = match t.until.filter(|u| *u > at) {
                Some(u) => first.and_time(u),
                None => start + length,
            };
            let mut lines = timed(start, end);
            // With a TZID, RFC 5545 requires UNTIL to be in UTC.
            let last = t.end.and_then(|e| e.date().and_hms_opt(23, 59, 59));
            lines.push(rule(last.map(|l| match zone.name {
                Some(_) => format!("{}Z", (zone.to_utc)(l).format(STAMP)),
                None => l.format(STAMP).to_string(),
            })));
            lines.extend(
                t.skip
                    .iter()
                    .map(|d| format!("EXDATE{tzid}:{}", d.and_time(at).format(STAMP))),
            );
            lines
        }
        Repeat::Anytime => {
            let next = first.checked_add_days(Days::new(1))?;
            let mut lines = vec![
                format!("DTSTART;VALUE=DATE:{}", first.format(DAY)),
                format!("DTEND;VALUE=DATE:{}", next.format(DAY)),
                rule(t.end.map(|e| e.format(DAY).to_string())),
            ];
            lines.extend(
                t.skip
                    .iter()
                    .map(|d| format!("EXDATE;VALUE=DATE:{}", d.format(DAY))),
            );
            lines
        }
        Repeat::Never => match (t.start, t.end) {
            (Some(s), Some(e)) if e > s => timed(s, e),
            (Some(s), _) => timed(s, s + length),
            // Deadline only: the event ends at the deadline.
            (None, Some(e)) => timed(e - length, e),
            (None, None) => return None,
        },
    })
}

fn steps(out: &mut String, list: &[Step], level: usize, parent_done: bool, repeats: bool) {
    for s in list {
        let done = !repeats && (parent_done || s.done.is_some());
        let mark = if done { "x" } else { " " };
        out.push_str(&format!("\n{}[{mark}] {}", "  ".repeat(level), s.title));
        steps(out, &s.steps, level + 1, done, repeats);
    }
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace("\r\n", "\\n")
        .replace(['\n', '\r'], "\\n")
}

/// Lines of at most 75 bytes, without splitting characters (RFC 5545, 3.1).
fn push(out: &mut String, line: &str) {
    let mut len = 0;
    for c in line.chars() {
        if len + c.len_utf8() > 75 {
            out.push_str("\r\n ");
            len = 1;
        }
        out.push(c);
        len += c.len_utf8();
    }
    out.push_str("\r\n");
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveTime;

    #[test]
    fn repeats_are_one_event_with_a_rule() {
        let day = |d| NaiveDate::from_ymd_opt(2026, 12, d).unwrap();
        let store = Store {
            tasks: vec![
                Task {
                    id: 1,
                    name: "Gym; legs, back".into(),
                    desc: "é ".repeat(60),
                    repeat: Repeat::At(NaiveTime::from_hms_opt(7, 30, 0).unwrap()),
                    created: Some(day(1)),
                    end: day(31).and_hms_opt(12, 0, 0),
                    ..Task::default()
                },
                Task {
                    id: 2,
                    name: "Submit".into(),
                    end: day(24).and_hms_opt(17, 0, 0),
                    minutes: 60,
                    done: Some(day(22)),
                    ..Task::default()
                },
                Task {
                    id: 3,
                    name: "Someday".into(),
                    ..Task::default()
                },
            ],
            ..Store::default()
        };
        // A pretend time zone, three hours behind UTC.
        let zone = Zone {
            name: Some("America/Sao_Paulo".into()),
            to_utc: |local| local + TimeDelta::hours(3),
        };
        let (ics, kept, skipped) = export(&store, day(22).and_hms_opt(10, 0, 0).unwrap(), &zone);
        assert_eq!((kept, skipped), (2, 1));
        assert_eq!(ics.matches("BEGIN:VEVENT").count(), 2);
        assert!(ics.contains("SUMMARY:Gym\\; legs\\, back\r\n"));
        assert!(ics.contains(
            "DTSTART;TZID=America/Sao_Paulo:20261201T073000\r\n\
             DTEND;TZID=America/Sao_Paulo:20261201T080000\r\n"
        ));
        assert!(ics.contains("RRULE:FREQ=DAILY;UNTIL=20270101T025959Z\r\n"));
        assert!(ics.contains("SUMMARY:✓ Submit\r\n"));
        assert!(ics.contains("DTSTART;TZID=America/Sao_Paulo:20261224T160000\r\n"));
        assert!(ics.split("\r\n").all(|l| l.len() <= 75));
    }
}
