# Changelog

## 2.6.0

- Six home screen widgets on Android, written in Kotlin: tasks by tag, a to-do list that can be ticked, the next 7 days, the month, the tasks left today, and a figure from Wrapped.
- An experimental iPhone version, with the same widgets in Swift, built on request by GitHub.
- On phones, the app takes in the changes made by the widgets, and the change of day, when it comes back to the front.
- The C of the icon is centred.
- The APK is now built with `cargo-apk2`, which needs the Kotlin compiler (included in the Docker image).

## 2.5.3

- Fixed: the Android app closed as soon as it opened. The APK is now built with NDK r30, which the graphics library (Skia) needs, and a build with missing symbols fails instead of producing a broken APK.
- Fixed: on Linux the icon could be missing from the applications menu. The menu entry now gives the full path of the icon.

## 2.5.2

- The publishing and Termux scripts use the ID-based noreply address of GitHub when Git has no email set, so that commits are linked to accounts created after July 2017.

## 2.5.0

- Everything is now written in English: the interface, the messages, the documentation and the code comments. The Portuguese edition ends with version 2.4.0.
- The installation scripts have English names (`install.sh`, `install.ps1`, `install-termux.sh`, `publish.sh`), the removal argument is `remove`, and `calma --version` replaces `calma --versao`.
- Backup copies made by the app are now named `tarefas.damaged-<date>.json` and `calma-before-<date>.json`. The data file is still `tarefas.json`, so existing tasks load unchanged.
- The screen reader label in the week view now uses the singular when one task is hidden.

## 2.4.0

- Apache-2.0 licence with a `NOTICE` file, a contributing guide in the README, and the targets `make check` and `make licencas` (now `make licenses`).
- The version number is written in one place only (`Cargo.toml`), and a tag that does not match it publishes nothing.
- Importing a `.json` file can "Replace all": an exact copy, including the count of deleted tasks, with the previous data saved first.
- Fixed: when importing into an app that already held tasks, a task deleted on the other device could be counted twice in Wrapped. The count in the file is now imported only into an empty app or with "Replace all".

## 2.3.0

- Wrapped is drawn entirely in shades of green, chosen so that they can be told apart (also in the ring, the tags and the pie of months).
- A deleted task remains in the Wrapped figures, only as a number, by year and state.
- The month chosen in the pie gets an outline, and routines have a legend for done and missed days.

## 2.2.0

- Wrapped tab: the year in figures (task states, tags, days of the week, months, routines and fun facts).
- A task can be cancelled without being deleted, and resumed later.
- Repeating tasks now keep a history of completed days (misses count from this version onwards).
- In the editor, the choice "Once, Daily, Weekly, Monthly, Yearly" is visible at once.

## 2.1.0

- A button for the light and dark themes, with a transition, over a fixed palette of greens (Forest).
- A new icon on every platform, in the colours of the app.
- Tag filter in the lists and the calendar.
- Import of `.ics` calendars (and `.json` copies); export of everything as `.json`.
- Weekly, monthly and yearly repetition.
- Installation with one command from the releases published on GitHub.
- Data files and exports are readable by their owner only.
- Tag colours: six cool tones. Tags in the old colours move to the new ones.

## 2.0

- Slint interface with a clock, a mini calendar, a timeline and steps; Android.
