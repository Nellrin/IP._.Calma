# Changelog

## 2.8.0

- A new look, in glass: panes with a lit edge, pill-shaped buttons, softer greens and the Inter typeface. The icon is new as well.
- In the list, each task has a pane of its own, and the line takes the colour of every task it passes through. The steps stay inside the pane of their task.
- The list is divided into more periods, each with its dates: overdue, today, tomorrow, the next 7 days, the next 3 weeks, the next month, and later. Dates are written out ("5 January", "Thursday").
- The month shows the names of the tasks when there is room, the week shows blocks in the colours of the tags (as Today did), and the current time is marked in both.
- In the editor, the fields and the steps have a pane each. A new step is written below the others, with its time beside it, and the buttons of a step are on the right.
- Wrapped: the ring and the wheel of months are drawn in glass, with the chosen month standing out and its figure in the centre. The list of months has a column for the steps, and tags keep their own colours.
- On phones, the bar of tabs always stays above the buttons or the gesture line of the system.
- Widgets in glass. "Next 7 days" shows an area for each task, with its hour, and its name when the widget is made taller. "This month" also shows, fainter, what was done on past days.
- Fixed: after a dialog was closed with Escape, the keyboard shortcuts did nothing until the next click.

## 2.7.0

- Tasks start folded, and every step with sub-steps has its own arrow. The arrow and the count sit beside the name.
- A completed step stays in its place until the whole task is completed. In the Completed tab, tasks are folded and unfold to show every step.
- Steps can have five levels of sub-steps (previously two) and a time of their own. Completing a step takes its time off the task, and the times line up on the right of the list.
- The list is larger and grows with the window, small text is bolder, overdue tasks are red, and the timeline reaches the bottom of the window.
- In the editor, the steps extend to the edge of "Save", with "Cancel task" and "Delete task" beside it. Every text box scrolls. The button that leaves the editor is now called "Close".
- Fifteen tag colours (previously six), and a map to choose any other.
- A Today tab. The week and today show the whole day, from 00h00 to 23h59.
- The arrows are beside the month, the week or the year. On phones, a sideways swipe changes tab.
- Wrapped: "Month by month" takes the whole width, with a column of hours and the tags of the chosen month. "Hours" is now "Time spent" and counts what was completed in each month; it used to count what was scheduled. The fun facts are at the bottom, with six new rankings.
- New field: `minutes` in each step. An earlier version of Calma discards it on saving, and importing into one also removes the steps below the third level. The `collapsed` field of a task is no longer used.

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
