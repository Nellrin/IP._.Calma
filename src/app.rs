//! Connects the model to the interface. No timers are running: the app only
//! wakes up when there is an event.

use crate::model::*;
use crate::storage::{self, Storage};
use crate::ui::*;
use crate::{clock, filter, ics, import, model, stats, system, view, wrapped};
use chrono::{Datelike, Days, Months, NaiveDate, Timelike};
use slint::{Color, ComponentHandle, Model, SharedString};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

/// How long a completed task stays in place, already faded, before leaving the list.
const LINGER: Duration = Duration::from_millis(700);

/// The task open in the editor. The text fields live in the interface; the
/// steps, tags and colours live here until Save is pressed.
struct Draft {
    original: Task,
    steps: Vec<Step>,
    tags: Vec<String>,
    colors: BTreeMap<String, u32>,
    repeat: i32,
    every: Every,
    /// Step whose text box is open, and whether it was just created.
    editing: Option<(Path, bool)>,
    snapshot: String,
}

/// What to do if the answer to the question is "yes".
enum Pending {
    Discard,
    Delete(u64),
    Replace(Box<Store>),
    Quit,
}

struct State {
    store: Store,
    storage: Storage,
    view: i32,
    month: NaiveDate,
    week: NaiveDate,
    picked: NaiveDate,
    /// What is unfolded in the lists. It is not saved: on opening, everything is folded.
    open: view::Open,
    /// Tasks just ticked, still in the list.
    linger: Vec<u64>,
    week_height: f32,
    draft: Option<Draft>,
    pick_month: NaiveDate,
    dial: f32,
    grabbed: i32,
    placed: bool,
    pending: Option<Pending>,
    /// Tag filter. It is not saved: on opening, everything is shown.
    hidden: BTreeSet<String>,
    tag_query: String,
    tag_page: usize,
    /// Wrapped: the year, the measure (0 created … 3 time spent) and the chosen month.
    year: i32,
    metric: i32,
    month_pick: usize,
}

fn today() -> NaiveDate {
    now().date()
}

/// The day whose tasks are listed beside the calendar.
fn picked(s: &State) -> NaiveDate {
    if s.view == 4 { today() } else { s.picked }
}

/// Rebuilds the screen that is in view.
fn refresh(ui: &MainWindow, s: &State) {
    let data = ui.global::<Data>();
    let now = now();
    let today = now.date();
    data.set_view(s.view);
    data.set_by_tag(s.store.sort_by_tag);
    data.set_zero_mode(s.store.quit_on_blur);
    data.set_light(s.store.light);
    let shown = filter::visible(&s.store, &s.hidden);
    let filtered_out = !s.store.tasks.is_empty() && shown.tasks.is_empty();
    let hidden = filter::tags(&s.store)
        .iter()
        .filter(|t| s.hidden.contains(*t))
        .count();
    data.set_filter_hidden(hidden as i32);
    match s.view {
        0 | 1 => {
            let (rows, n) = if s.view == 0 {
                view::timeline(&shown, &s.open, &s.linger, now)
            } else {
                view::completed(&shown, &s.open, &s.linger, today)
            };
            let summary = match (s.view, n) {
                (0, 1) => "1 task to do".to_string(),
                (0, n) => format!("{n} tasks to do"),
                (_, 1) => "1 completed task".to_string(),
                (_, n) => format!("{n} completed tasks"),
            };
            let empty = match (rows.is_empty(), s.view) {
                (false, _) => "",
                (true, _) if filtered_out => "Nothing with the selected tags.",
                (true, 1) => "Tasks you mark as done appear here, by tag.",
                _ if s.store.tasks.is_empty() => {
                    "There are no tasks yet. Create the first one with +."
                }
                _ => "Everything is done. Take a breath.",
            };
            // Short: it has to fit a phone, where this note matters more than the rest.
            data.set_summary(match hidden {
                0 => summary.into(),
                _ => format!("{n} shown").into(),
            });
            data.set_empty(empty.into());
            data.set_rows(view::model(rows));
        }
        2 => {
            data.set_cal_title(view::month_title(s.month).into());
            data.set_cal_short(SharedString::new());
            data.set_cells(view::model(view::month_cells(
                s.month,
                Some(s.picked),
                now,
                Some(&shown),
            )));
            data.set_agenda_title(view::agenda_title(s.picked).into());
            data.set_agenda(view::model(view::agenda(&shown, s.picked, today)));
        }
        3 | 4 => {
            let w = if s.view == 3 {
                data.set_cal_title(view::week_title(s.week, false).into());
                data.set_cal_short(view::week_title(s.week, true).into());
                view::week(&shown, s.week, 7, s.week_height, now)
            } else {
                data.set_cal_title(view::day_title(today).into());
                view::week(&shown, today, 1, s.week_height, now)
            };
            data.set_week(view::model(w.days));
            data.set_chip_lines(w.chip_lines);
            data.set_chips(view::model(w.chips));
            data.set_bars(view::model(w.bars));
            data.set_more(view::model(w.more));
            data.set_grid_height(w.grid_height);
            data.set_scroll_y(w.scroll_y);
            data.set_agenda_title(view::agenda_title(picked(s)).into());
            data.set_agenda(view::model(view::agenda(&shown, picked(s), today)));
            data.set_hours(view::model(w.hours));
            data.set_now_y(w.now_y);
            data.set_today_column(w.today_column);
        }
        _ => {
            let chosen = (s.year, s.metric, s.month_pick);
            wrapped::show(ui, &shown, &s.store, &s.hidden, chosen, now);
        }
    }
}

/// The page of tags in the filter window.
fn show_filter(ui: &MainWindow, s: &mut State) {
    let data = ui.global::<Data>();
    let all = filter::tags(&s.store);
    let (names, page, pages) = filter::page(&all, &s.tag_query, s.tag_page);
    s.tag_page = page;
    let tags: Vec<FilterTag> = names
        .iter()
        .map(|&name| FilterTag {
            name: name.into(),
            // Transparent: "Untagged" has no colour.
            color: if name == model::NO_TAG {
                Color::default()
            } else {
                view::rgb(s.store.color_of(name))
            },
            shown: !s.hidden.contains(name),
        })
        .collect();
    data.set_filter_total(all.len() as i32);
    data.set_filter_page(page as i32 + 1);
    data.set_filter_pages(pages as i32);
    // If the rows are the same, they change in place, so the keyboard keeps focus.
    let old = data.get_filter_tags();
    let same =
        old.row_count() == tags.len() && old.iter().zip(&tags).all(|(a, b)| a.name == b.name);
    if same {
        for (i, tag) in tags.into_iter().enumerate() {
            old.set_row_data(i, tag);
        }
    } else {
        data.set_filter_tags(view::model(tags));
    }
}

fn warn(ui: &MainWindow, text: &str) {
    let ask = ui.global::<Ask>();
    ask.set_yes(SharedString::new());
    ask.set_text(text.into());
}

fn ask(ui: &MainWindow, s: &mut State, text: &str, yes: &str, pending: Pending) {
    s.pending = Some(pending);
    let ask = ui.global::<Ask>();
    ask.set_yes(yes.into());
    ask.set_text(text.into());
}

fn local_zone() -> Option<String> {
    // The TZ variable governs local time, so it also governs the zone name.
    std::env::var("TZ")
        .ok()
        .filter(|tz| tz.contains('/') && !tz.starts_with(['/', ':']))
        .or_else(|| iana_time_zone::get_timezone().ok())
}

/// Saves a file to the Downloads folder and returns its path.
fn write_download(extension: &str, contents: &[u8]) -> Result<PathBuf, String> {
    let dir = system::downloads_dir().ok_or("The Downloads folder was not found.")?;
    let day = model::now().format("%Y-%m-%d");
    let path = dir.join(format!("calma-{day}.{extension}"));
    write_file(&path, contents)?;
    Ok(path)
}

fn write_file(path: &std::path::Path, contents: &[u8]) -> Result<(), String> {
    storage::create_private(path)
        .and_then(|mut f| {
            f.write_all(contents)?;
            f.sync_all()
        })
        .map_err(|e| format!("Could not save {}:\n{e}", path.display()))
}

/// Saves the .ics and returns the message for the user.
fn export_ics(store: &Store) -> String {
    let now = chrono::Utc::now().naive_utc();
    let zone = ics::Zone {
        name: local_zone(),
        to_utc: |local| {
            local
                .and_local_timezone(chrono::Local)
                .earliest()
                .map_or(local, |d| d.naive_utc())
        },
    };
    let (ics, kept, skipped) = ics::export(store, now, &zone);
    if kept == 0 {
        return "There are no dated tasks to export.".into();
    }
    let path = match write_download("ics", ics.as_bytes()) {
        Ok(path) => path,
        Err(e) => return e,
    };
    let mut text = format!(
        "{kept} task(s) exported to:\n{}\n\nImport this file into Google Calendar or Proton Calendar.",
        path.display()
    );
    let cancelled = store.tasks.iter().filter(|t| t.cancelled.is_some()).count();
    if cancelled > 0 {
        text += &format!("\n\n{cancelled} cancelled task(s) were left out.");
    }
    if skipped > 0 {
        text += &format!("\n\n{skipped} undated task(s) were left out.");
    }
    text
}

/// Everything as stored, to take to another computer or to keep.
fn export_json(store: &Store) -> String {
    let written = serde_json::to_vec_pretty(store)
        .map_err(|e| e.to_string())
        .and_then(|bytes| write_download("json", &bytes));
    match written {
        Ok(path) => format!(
            "Full backup saved to:\n{}\n\nIt is not encrypted, so keep it somewhere private.",
            path.display()
        ),
        Err(e) => e,
    }
}

/// The text of a file to import, subject to the size and type limits.
fn read_import(path: &str) -> Result<String, String> {
    let path = path.trim().trim_matches(['"', '\'']);
    let path = match path.strip_prefix("~/") {
        Some(rest) => std::env::var_os("HOME").map(|h| PathBuf::from(h).join(rest)),
        None => None,
    }
    .unwrap_or_else(|| PathBuf::from(path));
    let fail = |e: std::io::Error| format!("Could not open {}:\n{e}", path.display());
    let meta = std::fs::metadata(&path).map_err(fail)?;
    // Regular files only: a device or a pipe would freeze the app.
    if !meta.is_file() {
        return Err("That is not a file.".into());
    }
    if meta.len() > import::MAX_BYTES {
        return Err("The file is larger than 10 MB.".into());
    }
    let bytes = std::fs::read(&path).map_err(fail)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Reads an .ics or .json file and merges it into the tasks. Returns the message.
fn import_path(store: &mut Store, path: &str, past: bool) -> Result<String, String> {
    let text = read_import(path)?;
    let report = if text
        .trim_start_matches('\u{feff}')
        .trim_start()
        .starts_with('{')
    {
        import::json(store, &text)?
    } else {
        let zone = local_zone();
        let options = import::Options {
            today: today(),
            past,
            zone: zone.as_deref(),
            to_local: &|utc| utc.and_utc().with_timezone(&chrono::Local).naive_local(),
        };
        import::ics(store, &text, &options)?
    };
    let mut message = format!("Imported: {}.", report.added);
    for (n, what) in [
        (report.existing, "Already here"),
        (report.past, "Past events left out"),
        (report.once, "Unsupported repetitions (imported once)"),
        (report.zones, "Unknown time zones (time kept as written)"),
    ] {
        if n > 0 {
            message += &format!("\n{what}: {n}.");
        }
    }
    if report.counts_left_out {
        message += "\nThe file's count of deleted tasks is only imported with \"Replace all\".";
    }
    Ok(message)
}

/// Replaces everything with the `new` backup, first saving what there was in the
/// import folder, so that it can be undone the same way. Returns the message.
fn replace(s: &mut State, new: Store) -> String {
    let mut kept = String::new();
    if !s.store.tasks.is_empty() || !s.store.deleted.is_empty() {
        let Some(dir) = system::import_dir() else {
            return "No place to keep a backup was found. Nothing was changed.".into();
        };
        let stamp = model::now().format("%Y%m%d-%H%M%S");
        let path = dir.join(format!("calma-before-{stamp}.json"));
        let written = serde_json::to_vec_pretty(&s.store)
            .map_err(|e| e.to_string())
            .and_then(|bytes| write_file(&path, &bytes));
        if let Err(e) = written {
            return format!("{e}\nNothing was changed.");
        }
        kept = format!("\n\nYour previous tasks were saved to:\n{}", path.display());
    }
    if let Err(e) = s.storage.save(&new) {
        return format!("The tasks could not be saved:\n{e}");
    }
    let n = new.tasks.len();
    s.store = new;
    s.hidden.clear();
    s.open.clear();
    s.linger.clear();
    format!("Replaced: you now have {n} task(s).{kept}")
}

/// Back in front: a widget may have ticked a task, and the day may have changed.
#[cfg(any(target_os = "android", target_os = "ios"))]
fn resume(ui: &MainWindow, s: &mut State) {
    if let Some(store) = s.storage.reload() {
        s.store = store;
        // The task in the editor keeps its text, but not an outdated completion.
        if let Some(d) = &mut s.draft
            && let Some(t) = s.store.task(d.original.id)
        {
            d.original.done = t.done;
            d.original.history.clone_from(&t.history);
        }
    }
    refresh(ui, s);
}

fn save(ui: &MainWindow, s: &State) {
    if let Err(e) = s.storage.save(&s.store) {
        warn(ui, &format!("The tasks could not be saved:\n{e}"));
    }
}

// ---------------------------------------------------------------- editor

fn fingerprint(ui: &MainWindow, d: &Draft) -> String {
    let f = ui.global::<Form>();
    let fields = [
        f.get_name(),
        f.get_desc(),
        f.get_tags(),
        f.get_minutes(),
        f.get_start_date(),
        f.get_start_time(),
        f.get_end_date(),
        f.get_end_time(),
        f.get_new_step(),
        f.get_new_time(),
    ]
    .join("\u{1}");
    let colors: Vec<_> = d.tags.iter().map(|t| d.colors.get(t)).collect();
    let pending = d
        .editing
        .as_ref()
        .map(|_| (f.get_step_text(), f.get_step_time()));
    format!(
        "{fields}\u{1}{}{:?}{:?}{colors:?}{pending:?}",
        d.repeat, d.every, d.steps
    )
}

fn is_dirty(ui: &MainWindow, s: &State) -> bool {
    ui.global::<Form>().get_open()
        && s.draft
            .as_ref()
            .is_some_and(|d| fingerprint(ui, d) != d.snapshot)
}

fn show_steps(ui: &MainWindow, d: &Draft) {
    let mut task = d.original.clone();
    task.steps = d.steps.clone();
    let editing = d.editing.as_ref().map(|(p, _)| &p[..]);
    let f = ui.global::<Form>();
    f.set_steps(view::model(view::step_rows(&task, editing, today())));
    // Without its own time and dates, the task takes what its steps add up to.
    (task.minutes, task.until, task.start, task.end) = (0, None, None, None);
    f.set_steps_note(match task.time(&[], today()) {
        (0, _) => SharedString::new(),
        (total, left) if left == 0 || left == total => fmt_minutes(total).into(),
        (total, left) => format!("{} left of {}", fmt_minutes(left), fmt_minutes(total)).into(),
    });
}

fn show_chips(ui: &MainWindow, store: &Store, d: &mut Draft) {
    let f = ui.global::<Form>();
    let tags = d.tags.clone();
    let chips: Vec<TagChip> = tags
        .iter()
        .map(|tag| {
            let saved = store
                .tag_colors
                .contains_key(tag)
                .then(|| store.color_of(tag));
            let color = match d.colors.get(tag).copied().or(saved) {
                Some(c) => c,
                None => store.free_color(&d.colors.values().copied().collect::<Vec<_>>()),
            };
            d.colors.insert(tag.clone(), color);
            TagChip {
                name: tag.as_str().into(),
                color: view::rgb(color),
            }
        })
        .collect();
    let selected = (f.get_tag().max(0) as usize).min(chips.len().saturating_sub(1));
    f.set_tag(selected as i32);
    let hex = tags
        .get(selected)
        .and_then(|t| d.colors.get(t))
        .map_or(String::new(), |c| format!("#{c:06x}"));
    f.set_hex(hex.into());
    f.set_chips(view::model(chips));
}

/// What an imported series carries that the editor does not show.
fn repeat_note(original: &Task, every: Every) -> String {
    if every != original.every {
        return String::new();
    }
    let mut parts = Vec::new();
    if original.interval > 1 {
        let unit = match every {
            Every::Day => "days",
            Every::Week => "weeks",
            Every::Month => "months",
            Every::Year => "years",
        };
        parts.push(format!("every {} {unit}", original.interval));
    }
    if every == Every::Week && original.weekdays != 0 {
        let days: Vec<&str> = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
            .into_iter()
            .enumerate()
            .filter(|(i, _)| original.weekdays & (1 << i) != 0)
            .map(|(_, d)| d)
            .collect();
        parts.push(format!("on {}", days.join(", ")));
    }
    if !original.skip.is_empty() {
        parts.push(format!("except {} date(s)", original.skip.len()));
    }
    if parts.is_empty() {
        return String::new();
    }
    format!("Keeps: {}.", parts.join("; "))
}

fn open_editor(ui: &MainWindow, s: &mut State, id: Option<u64>, day: Option<NaiveDate>) {
    let now = now();
    let original = id
        .and_then(|id| s.store.task(id))
        .cloned()
        .unwrap_or_else(|| {
            let start = match day {
                Some(d) => d.and_hms_opt(9, 0, 0),
                None => now.date().and_hms_opt((now.hour() + 1).min(23), 0, 0),
            };
            let last = |t: chrono::NaiveDateTime| t.date().and_hms_opt(23, 59, 0).unwrap_or(t);
            Task {
                start,
                end: start.map(|t| (t + chrono::Duration::hours(1)).min(last(t))),
                created: Some(now.date()),
                ..Task::default()
            }
        });
    let t = &original;
    let f = ui.global::<Form>();
    let date = |d: Option<chrono::NaiveDateTime>| d.map(|d| fmt_date(d.date())).unwrap_or_default();
    let time = |d: Option<chrono::NaiveDateTime>| d.map(|d| fmt_time(d.time())).unwrap_or_default();
    let (repeat, start_time, end_time) = match t.repeat {
        Repeat::Never => (0, time(t.start), time(t.end)),
        Repeat::At(at) => (1, fmt_time(at), t.until.map(fmt_time).unwrap_or_default()),
        Repeat::Anytime => (2, String::new(), String::new()),
    };
    f.set_existing(t.id != 0);
    f.set_cancelled(t.cancelled.is_some());
    f.set_name(t.name.as_str().into());
    f.set_desc(t.desc.as_str().into());
    f.set_tags(t.tags.join(", ").into());
    f.set_minutes(if t.minutes > 0 {
        fmt_minutes(t.minutes).into()
    } else {
        SharedString::new()
    });
    f.set_start_date(date(t.start).into());
    f.set_start_time(start_time.into());
    f.set_end_date(date(t.end).into());
    f.set_end_time(end_time.into());
    f.set_repeat(repeat);
    f.set_every(t.every as i32);
    f.set_repeat_note(repeat_note(t, t.every).into());
    f.set_error(SharedString::new());
    f.set_selected(SharedString::new());
    f.set_step_text(SharedString::new());
    f.set_new_step(SharedString::new());
    f.set_new_time(SharedString::new());
    f.set_tag(0);
    f.set_palette(view::model(PALETTE.iter().map(|&c| view::rgb(c)).collect()));

    let mut draft = Draft {
        steps: t.steps.clone(),
        tags: t.tags.clone(),
        colors: BTreeMap::new(),
        repeat,
        every: t.every,
        editing: None,
        snapshot: String::new(),
        original,
    };
    show_chips(ui, &s.store, &mut draft);
    show_steps(ui, &draft);
    draft.snapshot = fingerprint(ui, &draft);
    s.draft = Some(draft);
    f.set_open(true);
}

fn close_editor(ui: &MainWindow, s: &mut State) {
    s.draft = None;
    ui.global::<Form>().set_open(false);
    ui.global::<Picker>().set_mode(0);
    refresh(ui, s);
    ui.invoke_focus_root();
}

/// The task as typed in the form.
fn read_form(ui: &MainWindow, d: &Draft) -> Result<Task, String> {
    let f = ui.global::<Form>();
    let today = today();
    let mut t = d.original.clone();
    t.name = f.get_name().trim().to_string();
    if t.name.is_empty() {
        return Err("Enter a name for the task.".into());
    }
    t.desc = f.get_desc().trim().to_string();
    t.tags = d.tags.clone();
    t.minutes = parse_minutes(&f.get_minutes())
        .ok_or("Time required: use, for example, 45min, 2h or 1h30.")?;
    t.steps = d.steps.clone();

    let date = |text: SharedString, what: &str| match text.trim() {
        "" => Ok(None),
        v => parse_date(v, today)
            .map(Some)
            .ok_or(format!("{what}: invalid date (YYYY/MM/DD).")),
    };
    let time = |text: SharedString, what: &str| match text.trim() {
        "" => Ok(None),
        v => parse_time(v)
            .map(Some)
            .ok_or(format!("{what}: invalid time (00h00 to 23h59).")),
    };
    let (from, to) = if d.repeat == 0 {
        ("Start", "End")
    } else {
        ("From", "Until")
    };
    let start_date = date(f.get_start_date(), from)?;
    let end_date = date(f.get_end_date(), to)?;
    let mut start_time = time(f.get_start_time(), from)?;
    let mut end_time = time(f.get_end_time(), to)?;
    if d.repeat == 2 {
        (start_time, end_time) = (None, None);
    }
    // Changing the rhythm discards the details of the old one.
    if d.repeat == 0 || d.every != d.original.every {
        (t.interval, t.weekdays) = (0, 0);
        t.skip = Vec::new();
    }
    t.every = if d.repeat == 0 { Every::Day } else { d.every };
    // Under a new rhythm, earlier days do not count as missed, only from today.
    if d.repeat != 0 && (!d.original.repeats() || d.original.every != t.every) {
        t.since = Some(today);
    }

    let midnight = chrono::NaiveTime::MIN;
    let last = chrono::NaiveTime::from_hms_opt(23, 59, 0).unwrap_or(midnight);

    t.until = None;
    if d.repeat == 0 {
        // Times without a date apply to today (or to the start day).
        let start_day = start_date.or(start_time.map(|_| today));
        let end_day = end_date.or(end_time.map(|_| start_day.unwrap_or(today)));
        t.start = start_day.map(|day| day.and_time(start_time.unwrap_or(midnight)));
        t.end = end_day.map(|day| day.and_time(end_time.unwrap_or(last)));
        t.repeat = Repeat::Never;
        if let (Some(s), Some(e)) = (t.start, t.end)
            && e < s
        {
            return Err("The end is before the start.".into());
        }
    } else {
        t.start = start_date.map(|day| day.and_time(start_time.unwrap_or(midnight)));
        t.end = end_date.map(|day| day.and_time(end_time.unwrap_or(last)));
        t.repeat = if d.repeat == 1 {
            let at = start_time.ok_or("Enter the daily time in the Time field under From.")?;
            if let Some(until) = end_time {
                if until <= at {
                    return Err("The end time must be after the start time.".into());
                }
                t.until = Some(until);
            }
            Repeat::At(at)
        } else {
            Repeat::Anytime
        };
        if let (Some(a), Some(b)) = (start_date, end_date)
            && b < a
        {
            return Err("The end is before the start.".into());
        }
    }
    Ok(t)
}

const STEP_TIME: &str = "Time of the step: use, for example, 45min, 2h or 3h40.";

/// Closes a step's text boxes. Without a name, a new step disappears and an existing one
/// keeps the name it had. With a time that cannot be read, they stay open (`false`).
fn commit_step(ui: &MainWindow, d: &mut Draft) -> bool {
    let f = ui.global::<Form>();
    let Some((path, new)) = &d.editing else {
        return true;
    };
    let Some(minutes) = parse_minutes(&f.get_step_time()) else {
        f.set_error(STEP_TIME.into());
        f.set_step_clock(true);
        return false;
    };
    let text = f.get_step_text().trim().to_string();
    if text.is_empty() && *new {
        remove_step(&mut d.steps, path);
    } else if let Some(step) = step_mut(&mut d.steps, path) {
        step.minutes = minutes;
        if !text.is_empty() {
            step.title = text;
        }
    }
    d.editing = None;
    if f.get_error() == STEP_TIME {
        f.set_error(SharedString::new());
    }
    true
}

/// Adds the step written below the others. `false` if its time cannot be read.
fn append_step(ui: &MainWindow, d: &mut Draft) -> bool {
    let f = ui.global::<Form>();
    let title = f.get_new_step().trim().to_string();
    if title.is_empty() {
        return true;
    }
    let Some(minutes) = parse_minutes(&f.get_new_time()) else {
        f.set_error(STEP_TIME.into());
        return false;
    };
    if let Some(step) = add_step(&mut d.steps, &[]).and_then(|p| step_mut(&mut d.steps, &p)) {
        (step.title, step.minutes) = (title, minutes);
    }
    f.set_new_step(SharedString::new());
    f.set_new_time(SharedString::new());
    if f.get_error() == STEP_TIME {
        f.set_error(SharedString::new());
    }
    true
}

/// Opens the text boxes of a step, with the keyboard on its name or on its time.
fn edit_step(ui: &MainWindow, d: &mut Draft, path: Path, time: bool) {
    let Some(step) = step_mut(&mut d.steps, &path) else {
        return;
    };
    let f = ui.global::<Form>();
    f.set_step_text(step.title.as_str().into());
    f.set_step_time(match step.minutes {
        0 => SharedString::new(),
        minutes => fmt_minutes(minutes).into(),
    });
    f.set_step_clock(time);
    d.editing = Some((path, false));
}

/// Applies a change to the draft's step tree and redraws it.
fn with_steps(ui: &MainWindow, s: &mut State, change: impl FnOnce(&mut Draft)) {
    if let Some(d) = &mut s.draft {
        change(d);
        show_steps(ui, d);
    }
}

/// Saves what is in the editor; with `flip`, cancels or resumes the task.
fn save_draft(ui: &MainWindow, s: &mut State, flip: bool) {
    let State {
        store,
        draft,
        hidden,
        open,
        ..
    } = s;
    let Some(d) = draft else { return };
    if !commit_step(ui, d) || !append_step(ui, d) {
        return;
    }
    show_steps(ui, d);
    match read_form(ui, d) {
        Ok(mut task) => {
            if flip {
                task.toggle_cancelled(today());
            }
            for tag in &task.tags {
                if let Some(&c) = d.colors.get(tag) {
                    store.tag_colors.insert(tag.clone(), c);
                }
            }
            // What has just been saved must stay in view.
            if task.tags.is_empty() {
                hidden.remove(model::NO_TAG);
            }
            for tag in &task.tags {
                hidden.remove(tag);
            }
            // The steps may have changed places, so only the task itself stays unfolded.
            open.retain(|(id, path)| *id != task.id || path.is_empty());
            store.upsert(task);
            save(ui, s);
            close_editor(ui, s);
        }
        Err(message) => ui.global::<Form>().set_error(message.into()),
    }
}

// ---------------------------------------------------------------- clock and dates

fn show_clock(ui: &MainWindow, dial: f32) {
    let p = ui.global::<Picker>();
    let (start, end) = (p.get_start(), p.get_end());
    let text = |m: i32| {
        if m < 0 {
            "--h--".to_string()
        } else {
            fmt_hm(m as u32)
        }
    };
    p.set_start_text(text(start).into());
    p.set_end_text(text(end).into());

    let f = ui.global::<Form>();
    let today = today();
    let days = match (
        parse_date(&f.get_start_date(), today),
        parse_date(&f.get_end_date(), today),
    ) {
        (Some(a), Some(b)) if f.get_repeat() == 0 => (b - a).num_days().max(0),
        _ => 0,
    };
    let (mut am, mut pm, mut span) = (String::new(), String::new(), String::new());
    if start >= 0 && end >= 0 {
        let (a, b) = (start as u32, end as u32);
        am = clock::sector(a, b, false);
        pm = clock::sector(a, b, true);
        let total = days * 1440 + i64::from(end) - i64::from(start);
        span = match total {
            t if t > 0 && days > 0 => format!("+{days} d · {}", fmt_minutes((t % 1440) as u32)),
            t if t > 0 => fmt_minutes(t as u32),
            0 => String::new(),
            _ => "past midnight".into(),
        };
    }
    p.set_am_arc(am.into());
    p.set_pm_arc(pm.into());
    p.set_span(span.into());
    for (minute, is_start) in [(start, true), (end, false)] {
        if minute >= 0 {
            let (x, y) = clock::handle_pos(minute as u32, dial);
            if is_start {
                p.set_start_x(x);
                p.set_start_y(y);
            } else {
                p.set_end_x(x);
                p.set_end_y(y);
            }
        }
    }
}

fn set_hand(ui: &MainWindow, which: i32, minute: i32) {
    let p = ui.global::<Picker>();
    if which == 0 {
        p.set_start(minute);
    } else {
        p.set_end(minute);
    }
}

fn confirm_clock(ui: &MainWindow, s: &State) {
    let p = ui.global::<Picker>();
    let f = ui.global::<Form>();
    let (start, end) = (p.get_start(), p.get_end());
    let daily = s.draft.as_ref().is_some_and(|d| d.repeat != 0);
    let time = |m: i32| {
        if m < 0 {
            SharedString::new()
        } else {
            fmt_hm(m as u32).into()
        }
    };
    f.set_start_time(time(start));
    f.set_end_time(time(end));
    if !daily {
        let today = today();
        if start >= 0 && f.get_start_date().is_empty() {
            f.set_start_date(fmt_date(today).into());
        }
        if end >= 0 && f.get_end_date().is_empty() {
            let day = parse_date(&f.get_start_date(), today).unwrap_or(today);
            f.set_end_date(fmt_date(day).into());
        }
        // 22h00 → 02h00 on the same day: the end is on the next day.
        if start >= 0 && end >= 0 && end < start {
            let a = parse_date(&f.get_start_date(), today);
            if a.is_some() && a == parse_date(&f.get_end_date(), today) {
                let next = a.and_then(|d| d.succ_opt()).unwrap_or(today);
                f.set_end_date(fmt_date(next).into());
            }
        }
    }
    p.set_mode(0);
    ui.invoke_focus_root();
}

fn show_picker_month(ui: &MainWindow, s: &State) {
    let p = ui.global::<Picker>();
    let f = ui.global::<Form>();
    let today = today();
    let field = if p.get_mode() == 2 {
        f.get_end_date()
    } else {
        f.get_start_date()
    };
    p.set_month_title(view::month_title(s.pick_month).into());
    p.set_cells(view::model(view::month_cells(
        s.pick_month,
        parse_date(&field, today),
        now(),
        None,
    )));
}

fn choose_date(ui: &MainWindow, s: &State, text: SharedString) {
    let p = ui.global::<Picker>();
    let f = ui.global::<Form>();
    if p.get_mode() == 2 {
        f.set_end_date(text);
    } else {
        f.set_start_date(text.clone());
        // Keeps an old end from falling before the new start.
        let today = today();
        let daily = s.draft.as_ref().is_some_and(|d| d.repeat != 0);
        if let (Some(a), Some(b)) = (
            parse_date(&text, today),
            parse_date(&f.get_end_date(), today),
        ) && b < a
            && !daily
        {
            f.set_end_date(text);
        }
    }
    p.set_mode(0);
    ui.invoke_focus_root();
}

// ---------------------------------------------------------------- connections

fn shift(s: &mut State, by: i32) {
    if s.view == 5 {
        s.year = s.year.saturating_add(by).clamp(1970, 2200);
    } else if s.view == 3 {
        let week = Days::new(7);
        s.week = if by < 0 { s.week - week } else { s.week + week };
    } else {
        let month = Months::new(1);
        s.month = if by < 0 {
            s.month - month
        } else {
            s.month + month
        };
        s.picked = s.month;
    }
}

/// Connects an interface `callback` to a block with access to the window and state.
macro_rules! on {
    ($ui:ident, $state:ident, $global:ty, $event:ident,
     |$w:ident, $s:ident $(, $arg:ident : $kind:ty)*| $body:block) => {{
        let weak = $ui.as_weak();
        let state = $state.clone();
        $ui.global::<$global>().$event(move |$($arg: $kind),*| {
            let Some($w) = weak.upgrade() else { return };
            #[allow(unused_mut)]
            let mut $s = state.borrow_mut();
            $body
        });
    }};
}

fn wire(ui: &MainWindow, state: &Rc<RefCell<State>>) {
    on!(ui, state, Act, on_show, |ui, s, view: i32| {
        s.view = view;
        refresh(&ui, &s);
        ui.invoke_focus_root();
    });
    on!(ui, state, Act, on_sort, |ui, s, by_tag: bool| {
        s.store.sort_by_tag = by_tag;
        save(&ui, &s);
        refresh(&ui, &s);
    });
    on!(
        ui,
        state,
        Act,
        on_collapse,
        |ui, s, id: i32, path: SharedString| {
            let node = (id as u64, view::parse_path(&path));
            if !s.open.remove(&node) {
                s.open.insert(node);
            }
            refresh(&ui, &s);
        }
    );
    {
        let weak = ui.as_weak();
        let shared = state.clone();
        ui.global::<Act>().on_toggle(move |id, path| {
            let Some(ui) = weak.upgrade() else { return };
            let mut s = shared.borrow_mut();
            let (id, path) = (id as u64, view::parse_path(&path));
            let (today, from_list) = (today(), s.view == 0);
            let Some(t) = s.store.task_mut(id) else {
                return;
            };
            // The circle of a cancelled task resumes it.
            if t.cancelled.is_some() && path.is_empty() {
                t.toggle_cancelled(today);
                save(&ui, &s);
                refresh(&ui, &s);
                return;
            }
            let value = !t.is_done(&path, today);
            t.set_done(&path, value, today);
            if value && from_list && path.is_empty() {
                s.linger.push(id);
                let (weak, shared) = (weak.clone(), shared.clone());
                slint::Timer::single_shot(LINGER, move || {
                    let Some(ui) = weak.upgrade() else { return };
                    let mut s = shared.borrow_mut();
                    // Unticked in the meantime: it stays as it was.
                    if s.linger.contains(&id) {
                        s.linger.retain(|i| *i != id);
                        s.open.retain(|(i, _)| *i != id);
                        refresh(&ui, &s);
                    }
                });
            } else {
                s.linger.retain(|i| *i != id);
            }
            save(&ui, &s);
            refresh(&ui, &s);
        });
    }
    on!(ui, state, Act, on_edit, |ui, s, id: i32| {
        open_editor(&ui, &mut s, Some(id as u64), None);
    });
    on!(ui, state, Act, on_new_task, |ui, s, day: SharedString| {
        let day = (day == "picked").then(|| picked(&s));
        open_editor(&ui, &mut s, None, day);
    });
    on!(ui, state, Act, on_shift, |ui, s, by: i32| {
        shift(&mut s, by);
        refresh(&ui, &s);
    });
    on!(ui, state, Act, on_today, |ui, s| {
        let today = today();
        s.month = view::first_of_month(today);
        s.week = view::monday(today);
        s.picked = today;
        s.year = today.year();
        refresh(&ui, &s);
    });
    on!(ui, state, Act, on_pick, |ui, s, date: SharedString| {
        if let Some(day) = parse_date(&date, today()) {
            s.picked = day;
            s.month = view::first_of_month(day);
            refresh(&ui, &s);
        }
    });
    on!(ui, state, Act, on_open_day, |ui, s, date: SharedString| {
        if let Some(day) = parse_date(&date, today()) {
            s.picked = day;
            refresh(&ui, &s);
            ui.global::<Data>().set_day_list(true);
        }
    });
    on!(
        ui,
        state,
        Act,
        on_open_week,
        |ui, s, _date: SharedString| {
            s.week = view::monday(picked(&s));
            s.view = 3;
            refresh(&ui, &s);
        }
    );
    {
        // This arrives while the interface is being built, so it is handled afterwards.
        let weak = ui.as_weak();
        let state = state.clone();
        ui.global::<Act>().on_week_resized(move |height| {
            let (weak, state) = (weak.clone(), state.clone());
            slint::Timer::single_shot(Duration::ZERO, move || {
                let Some(ui) = weak.upgrade() else { return };
                let mut s = state.borrow_mut();
                if (s.week_height - height).abs() > 0.5 {
                    s.week_height = height;
                    refresh(&ui, &s);
                }
            });
        });
    }
    on!(ui, state, Stats, on_set_metric, |ui, s, metric: i32| {
        s.metric = metric.clamp(0, 3);
        refresh(&ui, &s);
    });
    on!(ui, state, Stats, on_set_month, |ui, s, month: i32| {
        s.month_pick = month.clamp(0, 11) as usize;
        refresh(&ui, &s);
    });
    on!(ui, state, Act, on_toggle_theme, |ui, s| {
        s.store.light = !s.store.light;
        save(&ui, &s);
        ui.global::<Data>().set_light(s.store.light);
    });
    on!(ui, state, Act, on_open_filter, |ui, s| {
        s.tag_query.clear();
        s.tag_page = 0;
        show_filter(&ui, &mut s);
        ui.global::<Data>().set_filter_open(true);
    });
    on!(ui, state, Act, on_toggle_tag, |ui, s, tag: SharedString| {
        if !s.hidden.remove(tag.as_str()) {
            s.hidden.insert(tag.to_string());
        }
        show_filter(&ui, &mut s);
        refresh(&ui, &s);
    });
    on!(
        ui,
        state,
        Act,
        on_search_tags,
        |ui, s, text: SharedString| {
            s.tag_query = text.to_string();
            s.tag_page = 0;
            show_filter(&ui, &mut s);
        }
    );
    on!(ui, state, Act, on_page_tags, |ui, s, step: i32| {
        // Going past the end is clamped in `filter::page`.
        s.tag_page = s.tag_page.saturating_add_signed(step as isize);
        show_filter(&ui, &mut s);
    });
    on!(ui, state, Act, on_show_all_tags, |ui, s, all: bool| {
        s.hidden = if all {
            BTreeSet::new()
        } else {
            filter::tags(&s.store).into_iter().collect()
        };
        show_filter(&ui, &mut s);
        refresh(&ui, &s);
    });
    on!(ui, state, Act, on_export_ics, |ui, s| {
        warn(&ui, &export_ics(&s.store));
    });
    on!(ui, state, Act, on_export_json, |ui, s| {
        warn(&ui, &export_json(&s.store));
    });
    on!(ui, state, Act, on_open_import, |ui, _s| {
        let data = ui.global::<Data>();
        let dir = system::import_dir();
        let files: Vec<ImportFile> = dir
            .as_deref()
            .map(system::importable)
            .unwrap_or_default()
            .iter()
            .map(|p| ImportFile {
                name: p
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .as_ref()
                    .into(),
                path: p.to_string_lossy().as_ref().into(),
            })
            .collect();
        let shown = dir.map_or(String::new(), |d| d.display().to_string());
        let hint = if files.is_empty() {
            format!("There are no .ics or .json files in {shown}")
        } else {
            format!("Files in {shown}")
        };
        data.set_import_hint(hint.into());
        data.set_import_files(view::model(files));
        data.set_import_replace(false);
        data.set_import_open(true);
    });
    on!(
        ui,
        state,
        Act,
        on_import_file,
        |ui, s, path: SharedString| {
            if path.trim().is_empty() {
                return;
            }
            let data = ui.global::<Data>();
            data.set_import_open(false);
            if data.get_import_replace() {
                match read_import(&path).and_then(|t| import::copy(&t, &s.store, today())) {
                    Ok(new) => {
                        let question = format!(
                            "Replace everything on this device with the file?\n\
                             Here: {} task(s). In the file: {}.\n\
                             A backup of your current tasks is saved first.",
                            s.store.tasks.len(),
                            new.tasks.len()
                        );
                        let new = Pending::Replace(Box::new(new));
                        ask(&ui, &mut s, &question, "Replace", new);
                    }
                    Err(e) => warn(&ui, &e),
                }
                return;
            }
            // Done on a copy: if saving fails, what is on screen does not change.
            let mut store = s.store.clone();
            let message = match import_path(&mut store, &path, data.get_import_past()) {
                Ok(message) => match s.storage.save(&store) {
                    Ok(()) => {
                        s.store = store;
                        // What has just been imported must not be hidden.
                        s.hidden.clear();
                        refresh(&ui, &s);
                        message
                    }
                    Err(e) => format!("The tasks could not be saved:\n{e}"),
                },
                Err(e) => e,
            };
            warn(&ui, &message);
        }
    );
    on!(ui, state, Act, on_set_zero_mode, |ui, s, value: bool| {
        s.store.quit_on_blur = value;
        save(&ui, &s);
        refresh(&ui, &s);
    });

    on!(ui, state, Form, on_tags_edited, |ui, s| {
        let State { store, draft, .. } = &mut *s;
        if let Some(d) = draft {
            d.tags = parse_tags(&ui.global::<Form>().get_tags(), store);
            show_chips(&ui, store, d);
        }
    });
    on!(ui, state, Form, on_set_repeat, |ui, s, repeat: i32| {
        let f = ui.global::<Form>();
        if let Some(d) = &mut s.draft {
            // Switching to daily with today's end date would end the series at once.
            if d.repeat == 0 && repeat != 0 {
                f.set_end_date(SharedString::new());
            }
            d.repeat = repeat;
            f.set_repeat(repeat);
        }
    });
    on!(ui, state, Form, on_set_every, |ui, s, every: i32| {
        let f = ui.global::<Form>();
        if let Some(d) = &mut s.draft {
            d.every =
                [Every::Day, Every::Week, Every::Month, Every::Year][every.clamp(0, 3) as usize];
            f.set_every(every);
            f.set_repeat_note(repeat_note(&d.original, d.every).into());
        }
    });
    on!(
        ui,
        state,
        Form,
        on_pick_color,
        |ui, s, color: slint::Color| {
            let State { store, draft, .. } = &mut *s;
            if let Some(d) = draft
                && let Some(tag) = d.tags.get(ui.global::<Form>().get_tag().max(0) as usize)
            {
                let c = u32::from(color.red()) << 16
                    | u32::from(color.green()) << 8
                    | u32::from(color.blue());
                d.colors.insert(tag.clone(), c);
                show_chips(&ui, store, d);
            }
        }
    );
    on!(ui, state, Form, on_hex_accepted, |ui, s| {
        let State { store, draft, .. } = &mut *s;
        let f = ui.global::<Form>();
        let hex = f.get_hex();
        let hex = hex.trim().trim_start_matches('#');
        let parsed = (hex.len() == 6)
            .then(|| u32::from_str_radix(hex, 16).ok())
            .flatten();
        if let Some(d) = draft
            && let Some(tag) = d.tags.get(f.get_tag().max(0) as usize)
        {
            match parsed {
                Some(c) => {
                    d.colors.insert(tag.clone(), c);
                    f.set_error(SharedString::new());
                }
                None => f.set_error("Colour: use the #RRGGBB format.".into()),
            }
            show_chips(&ui, store, d);
        }
    });
    on!(ui, state, Form, on_append_step, |ui, s| {
        with_steps(&ui, &mut s, |d| {
            append_step(&ui, d);
        });
    });
    on!(
        ui,
        state,
        Form,
        on_add_step,
        |ui, s, parent: SharedString| {
            with_steps(&ui, &mut s, |d| {
                if !commit_step(&ui, d) {
                    return;
                }
                if let Some(path) = add_step(&mut d.steps, &view::parse_path(&parent)) {
                    let f = ui.global::<Form>();
                    f.set_step_text(SharedString::new());
                    f.set_step_time(SharedString::new());
                    f.set_step_clock(false);
                    f.set_selected(SharedString::new());
                    d.editing = Some((path, true));
                }
            });
        }
    );
    on!(
        ui,
        state,
        Form,
        on_rename_step,
        |ui, s, path: SharedString| {
            with_steps(&ui, &mut s, |d| {
                if commit_step(&ui, d) {
                    edit_step(&ui, d, view::parse_path(&path), false);
                }
            });
        }
    );
    on!(
        ui,
        state,
        Form,
        on_time_step,
        |ui, s, path: SharedString| {
            with_steps(&ui, &mut s, |d| {
                if commit_step(&ui, d) {
                    edit_step(&ui, d, view::parse_path(&path), true);
                }
            });
        }
    );
    on!(
        ui,
        state,
        Form,
        on_delete_step,
        |ui, s, path: SharedString| {
            with_steps(&ui, &mut s, |d| {
                if !commit_step(&ui, d) {
                    return;
                }
                remove_step(&mut d.steps, &view::parse_path(&path));
                ui.global::<Form>().set_selected(SharedString::new());
            });
        }
    );
    on!(ui, state, Form, on_commit_step, |ui, s| {
        let mut closed = false;
        with_steps(&ui, &mut s, |d| closed = commit_step(&ui, d));
        if closed {
            ui.invoke_focus_root();
        }
    });
    on!(ui, state, Form, on_cancel_step, |ui, s| {
        with_steps(&ui, &mut s, |d| {
            if let Some((path, true)) = d.editing.take() {
                remove_step(&mut d.steps, &path);
            }
        });
        ui.invoke_focus_root();
    });
    on!(
        ui,
        state,
        Form,
        on_drag_step,
        |ui, s, from: i32, to: i32, level: i32| {
            with_steps(&ui, &mut s, |d| {
                let (mut from, mut to) = (from.max(0) as usize, to.max(0) as usize);
                // A new box that is still empty goes first, and the rows move up by one.
                let empty_new = d.editing.as_ref().is_some_and(|(_, new)| *new)
                    && ui.global::<Form>().get_step_text().trim().is_empty();
                if empty_new && let Some((path, _)) = &d.editing {
                    let gone = paths_of(&d.steps).iter().position(|p| p == path);
                    if let Some(gone) = gone {
                        from -= usize::from(from > gone);
                        to -= usize::from(to > gone);
                    }
                }
                if !commit_step(&ui, d) {
                    return;
                }
                if move_step(&mut d.steps, from, to, level.max(0) as usize) {
                    ui.global::<Form>().set_selected(SharedString::new());
                }
            });
        }
    );
    on!(
        ui,
        state,
        Form,
        on_nudge_step,
        |ui, s, path: SharedString, up: bool| {
            with_steps(&ui, &mut s, |d| {
                if !commit_step(&ui, d) {
                    return;
                }
                if let Some(new) = swap_step(&mut d.steps, &view::parse_path(&path), up) {
                    ui.global::<Form>().set_selected(view::path_text(&new));
                }
            });
        }
    );
    on!(ui, state, Form, on_save, |ui, s| {
        save_draft(&ui, &mut s, false);
    });
    on!(ui, state, Form, on_toggle_cancelled, |ui, s| {
        save_draft(&ui, &mut s, true);
    });
    on!(ui, state, Form, on_cancel, |ui, s| {
        if is_dirty(&ui, &s) {
            ask(
                &ui,
                &mut s,
                "Discard the changes?",
                "Discard",
                Pending::Discard,
            );
        } else {
            close_editor(&ui, &mut s);
        }
    });
    on!(ui, state, Form, on_remove, |ui, s| {
        if let Some(id) = s.draft.as_ref().map(|d| d.original.id) {
            ask(
                &ui,
                &mut s,
                "Delete this task and its steps?\nThis cannot be undone.\n\
                 Wrapped keeps only the count.",
                "Delete",
                Pending::Delete(id),
            );
        }
    });

    on!(ui, state, Picker, on_open_date, |ui, s, which: i32| {
        let f = ui.global::<Form>();
        let field = if which == 2 {
            f.get_end_date()
        } else {
            f.get_start_date()
        };
        let today = today();
        s.pick_month = view::first_of_month(parse_date(&field, today).unwrap_or(today));
        ui.global::<Picker>().set_mode(which);
        show_picker_month(&ui, &s);
        ui.invoke_focus_root();
    });
    on!(ui, state, Picker, on_shift_month, |ui, s, by: i32| {
        let month = Months::new(1);
        s.pick_month = if by < 0 {
            s.pick_month - month
        } else {
            s.pick_month + month
        };
        show_picker_month(&ui, &s);
    });
    on!(ui, state, Picker, on_choose, |ui, s, date: SharedString| {
        choose_date(&ui, &s, date);
    });
    on!(ui, state, Picker, on_open_clock, |ui, s, which: i32| {
        let f = ui.global::<Form>();
        let p = ui.global::<Picker>();
        let minutes = |text: SharedString| {
            parse_time(&text).map_or(-1, |t| (t.hour() * 60 + t.minute()) as i32)
        };
        p.set_start(minutes(f.get_start_time()));
        p.set_end(minutes(f.get_end_time()));
        p.set_active(which);
        p.set_mode(3);
        show_clock(&ui, s.dial);
    });
    {
        let weak = ui.as_weak();
        let state = state.clone();
        ui.global::<Picker>().on_dial_size(move |size| {
            let (weak, state) = (weak.clone(), state.clone());
            slint::Timer::single_shot(Duration::ZERO, move || {
                let Some(ui) = weak.upgrade() else { return };
                state.borrow_mut().dial = size;
                show_clock(&ui, size);
            });
        });
    }
    on!(ui, state, Picker, on_press, |ui, s, x: f32, y: f32| {
        let p = ui.global::<Picker>();
        let near = |minute: i32| {
            minute >= 0 && {
                let (hx, hy) = clock::handle_pos(minute as u32, s.dial);
                (hx - x).hypot(hy - y) < 24.0
            }
        };
        let (at_start, at_end) = (near(p.get_start()), near(p.get_end()));
        let which = match (at_start, at_end) {
            (true, false) => 0,
            (false, true) => 1,
            _ => p.get_active(),
        };
        s.grabbed = which;
        // Tapping away from the hands moves one there.
        s.placed = !(at_start || at_end);
        p.set_active(which);
        set_hand(&ui, which, clock::minute_at(x, y, s.dial) as i32);
        show_clock(&ui, s.dial);
    });
    on!(ui, state, Picker, on_drag, |ui, s, x: f32, y: f32| {
        set_hand(&ui, s.grabbed, clock::minute_at(x, y, s.dial) as i32);
        show_clock(&ui, s.dial);
    });
    on!(ui, state, Picker, on_release, |ui, s| {
        // Once the start is set, the next tap chooses the end.
        if s.placed && s.grabbed == 0 {
            ui.global::<Picker>().set_active(1);
        }
        s.placed = false;
    });
    on!(ui, state, Picker, on_select, |ui, s, which: i32| {
        ui.global::<Picker>().set_active(which);
        show_clock(&ui, s.dial);
    });
    on!(ui, state, Picker, on_nudge, |ui, s, by: i32| {
        let p = ui.global::<Picker>();
        let which = p.get_active();
        let current = if which == 0 {
            p.get_start()
        } else {
            p.get_end()
        };
        let next = if current < 0 {
            (9 + which) * 60
        } else {
            (current + by).rem_euclid(1440)
        };
        set_hand(&ui, which, next);
        show_clock(&ui, s.dial);
    });
    on!(ui, state, Picker, on_confirm, |ui, s| {
        confirm_clock(&ui, &s);
    });
    on!(ui, state, Picker, on_clear, |ui, s| {
        set_hand(&ui, 0, -1);
        set_hand(&ui, 1, -1);
        ui.global::<Picker>().set_active(0);
        show_clock(&ui, s.dial);
    });

    on!(ui, state, Ask, on_answer, |ui, s, yes: bool| {
        ui.global::<Ask>().set_text(SharedString::new());
        match (s.pending.take(), yes) {
            (Some(Pending::Quit), true) => {
                let _ = slint::quit_event_loop();
            }
            (Some(Pending::Discard), true) => close_editor(&ui, &mut s),
            (Some(Pending::Delete(id)), true) => {
                stats::delete(&mut s.store, id, now());
                save(&ui, &s);
                close_editor(&ui, &mut s);
            }
            (Some(Pending::Replace(new)), true) => {
                let message = replace(&mut s, *new);
                refresh(&ui, &s);
                warn(&ui, &message);
            }
            _ => ui.invoke_focus_root(),
        }
    });

    let weak = ui.as_weak();
    let state = state.clone();
    ui.window().on_close_requested(move || {
        use slint::CloseRequestResponse::{HideWindow, KeepWindowShown};
        let Some(ui) = weak.upgrade() else {
            return HideWindow;
        };
        let mut s = state.borrow_mut();
        if is_dirty(&ui, &s) {
            ask(
                &ui,
                &mut s,
                "Quit without saving this task?",
                "Quit",
                Pending::Quit,
            );
            KeepWindowShown
        } else {
            HideWindow
        }
    });
}

/// On losing focus the app returns memory (or quits, in zero mode). On regaining it
/// redraws, because the day may have changed in the meantime.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn watch_focus(ui: &MainWindow, state: &Rc<RefCell<State>>) {
    use slint::winit_030::{
        EventResult, WinitWindowAccessor,
        winit::{event::WindowEvent, window::Theme},
    };

    let focused = Rc::new(Cell::new(true));
    let seen = Cell::new(today());
    let weak = ui.as_weak();
    let state = state.clone();
    ui.window().on_winit_window_event(move |window, event| {
        if let WindowEvent::Focused(now_focused) = *event {
            // Dark title bar on Windows and macOS.
            window.with_winit_window(|w| w.set_theme(Some(Theme::Dark)));
            focused.set(now_focused);
            let (weak, state, focused) = (weak.clone(), state.clone(), focused.clone());
            if now_focused {
                if seen.replace(today()) != today() {
                    slint::Timer::single_shot(Duration::ZERO, move || {
                        let Some(ui) = weak.upgrade() else { return };
                        refresh(&ui, &state.borrow());
                    });
                }
            } else {
                // Waits a moment: a click away and straight back does not count.
                slint::Timer::single_shot(Duration::from_millis(400), move || {
                    let Some(ui) = weak.upgrade() else { return };
                    if focused.get() {
                        return;
                    }
                    let s = state.borrow();
                    // Zero mode: quits for good, but never with unsaved text.
                    if s.store.quit_on_blur && !is_dirty(&ui, &s) && s.pending.is_none() {
                        let _ = slint::quit_event_loop();
                    } else {
                        system::release_memory();
                    }
                });
            }
        }
        EventResult::Propagate
    });
}

#[cfg(any(target_os = "android", target_os = "ios"))]
thread_local! {
    static RESUME: RefCell<Option<Box<dyn Fn()>>> = const { RefCell::new(None) };
}

/// The phone has brought the app to the front.
#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn focused() {
    let _ = slint::invoke_from_event_loop(|| {
        RESUME.with_borrow(|resume| resume.iter().for_each(|f| f()));
    });
}

/// `private` is the app's own folder, on phones.
pub fn start(private: Option<PathBuf>) -> Result<(), slint::PlatformError> {
    let ui = MainWindow::new()?;
    ui.global::<Data>()
        .set_mobile(cfg!(any(target_os = "android", target_os = "ios")));
    wrapped::draw_wheels(&ui);
    // Links the window to calma.desktop (taskbar icon on Linux). Failure is harmless.
    let _ = slint::set_xdg_app_id("calma");

    let (storage, mut store, warning) = match storage::open(private) {
        storage::Open::Ready(storage, store, warning) => (storage, store, warning),
        storage::Open::AlreadyRunning => {
            let ask = ui.global::<Ask>();
            ask.set_text("Calma is already open.".into());
            let weak = ui.as_weak();
            ask.on_answer(move |_| {
                if let Some(ui) = weak.upgrade() {
                    let _ = ui.hide();
                }
            });
            return ui.run();
        }
    };
    ui.global::<Data>()
        .set_data_path(storage.path().display().to_string().into());

    let today = today();
    // Data from older versions: the history of repeating tasks starts today.
    let unsaved = store.migrate(today).then(|| storage.save(&store));
    let state = Rc::new(RefCell::new(State {
        store,
        storage,
        view: 0,
        month: view::first_of_month(today),
        week: view::monday(today),
        picked: today,
        open: view::Open::new(),
        linger: Vec::new(),
        week_height: 400.0,
        draft: None,
        pick_month: view::first_of_month(today),
        dial: 300.0,
        grabbed: 0,
        placed: false,
        pending: None,
        hidden: BTreeSet::new(),
        tag_query: String::new(),
        tag_page: 0,
        year: today.year(),
        metric: 0,
        month_pick: today.month0() as usize,
    }));
    wire(&ui, &state);
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    watch_focus(&ui, &state);
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let (weak, state) = (ui.as_weak(), state.clone());
        RESUME.set(Some(Box::new(move || {
            if let Some(ui) = weak.upgrade() {
                resume(&ui, &mut state.borrow_mut());
            }
        })));
    }
    refresh(&ui, &state.borrow());
    if let Some(warning) = warning {
        warn(&ui, &warning);
    } else if let Some(Err(e)) = unsaved {
        warn(&ui, &format!("The tasks could not be saved:\n{e}"));
    }
    ui.invoke_focus_root();
    ui.run()
}
