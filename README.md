# Calma

Calma is a task list with a calendar and a yearly summary called Wrapped, drawn in quiet shades of green. It is written in Rust, its [Slint](https://slint.dev) interface is rendered by the processor, and it uses no CPU while idle.

![The task list in the dark theme](docs/tasks.png)

| The week, in the light theme | Wrapped |
|---|---|
| ![The week view](docs/week.png) | ![Statistics for the year](docs/wrapped.png) |

![Calma on a phone screen: tasks, the month, the week and Wrapped](docs/phone.png)

The code is licensed under [Apache-2.0](LICENSE). To continue the work, start with [Development](#development). The ideas that remain to be built are listed under [Future implementations](#future-implementations).

## Contents

- [Features](#features)
- [Installation](#installation)
- [Using the app](#using-the-app)
- [Data, backups and several devices](#data-backups-and-several-devices)
- [Android](#android)
- [iPhone](#iphone)
- [Development](#development)
- [Architecture](#architecture)
- [Contributing](#contributing)
- [Publishing a release](#publishing-a-release)
- [Known limitations](#known-limitations)
- [Licence](#licence)
- [Future implementations](#future-implementations)

## Features

- Tasks with a name, a description, coloured tags, the time required, a start and an end.
- Steps with up to five levels of sub-steps, which fold, can be reordered by dragging and can each have a time.
- Daily, weekly, monthly or yearly repetition, with or without a set time.
- A timeline list ordered by deadline or by tag, and calendars for the month, the week and today.
- A tag filter, light and dark themes, and layouts for computers and phones.
- Six [home screen widgets](#widgets) on Android, one of which ticks tasks.
- A Wrapped tab with the statistics of the year.
- Import of `.ics` files (Google, Proton, Apple, Outlook) and export to `.ics` and `.json`.
- No accounts, network access or telemetry. Tasks stay in a file on your device.

On Linux, with about 160 tasks, the idle release build used no CPU and did not wake once in 20 seconds, with about 26 MB of memory. This was measured on a virtual screen (see [how to measure it](#tests-and-resource-use)).

## Installation

### Ready-made versions

Once the project has been [published on GitHub](#publishing-a-release), it can be installed without compiling.

On Linux (x86_64) and macOS, in a terminal:

```sh
curl -fsSL https://github.com/Nellrin/calma/releases/latest/download/install.sh | sh
```

On Windows, in PowerShell:

```powershell
irm https://github.com/Nellrin/calma/releases/latest/download/install.ps1 | iex
```

On Android (version 8 or newer, arm64), download `calma.apk` on the phone from `https://github.com/Nellrin/calma/releases/latest` and open it (see [Android](#android)).

To update, run the same command again; your tasks are kept. To remove the app on Linux and macOS, end the command with `| sh -s remove`. On Windows, delete the folder `%LOCALAPPDATA%\Programs\Calma` and the two shortcuts. The Linux version needs glibc 2.36 or newer (Ubuntu 24.04, Mint 22, Fedora, Arch, Manjaro).

These commands require a public repository. For a private repository, download the file from the releases page while signed in. The binaries carry no publisher signature, so Windows or macOS may show a warning the first time.

### Building on your own computer

You need [Rust](https://rustup.rs) 1.95 or newer. In the project folder:

| System | Commands | Installed in |
|---|---|---|
| Ubuntu, Mint, Fedora, Arch, Manjaro | `make deps`, then `make install` | `~/.local/bin` and the applications menu |
| macOS | `make deps`, then `make install` | `~/Applications/Calma.app` |
| Windows | `cargo install --path . --locked` | `%USERPROFILE%\.cargo\bin\calma.exe` |

On Windows you need the Visual Studio Build Tools with the "Desktop development with C++" workload. To remove the app, run `make uninstall` (your tasks are kept).

## Using the app

### Tasks and steps

Tasks are ordered by the nearest deadline, or by tag. Tapping the circle completes a task and tapping its name opens it. In deadline order, they are divided into overdue, today, tomorrow, the next 7 days, the next 3 weeks, the next month (up to the end of the following calendar month) and later, with the dates that each period covers. Each task has a pane of its own, and the line that joins them takes the colour of its first tag, or red when it is overdue. Steps branch off the line, with one branch per level.

Every task starts folded. The arrow beside its name, with the number of steps done, unfolds it, and a step that has sub-steps has an arrow of its own. A completed step stays in its place, faded, until the whole task is completed; the task then moves to the Completed tab, where it is folded again. The app does not remember what was unfolded once it is closed.

In the editor, a new step is written at the bottom of the list, with its time beside it. Pointing at a step with the mouse shows buttons to edit it, add a sub-step (up to five levels below a step), move it or delete it. Drag a step to reorder it, or drag it sideways to change its level. On a phone, tap a step to see the buttons, or press and hold it to drag.

### Time

A task and each of its steps can have a time required, such as `45min`, `2h` or `3h40`. The list shows it on the right. As steps are completed, their time comes off the steps above them and off the task, which then shows what is left and out of how much ("19h30 of 23h10"). A step without a time takes what its sub-steps add up to; if they add up to more than the step or the task was given, the sum is used.

### Tag colours

Each tag has a colour, chosen in the editor from fifteen, on a map with every RGB colour (the `+` after the last circle), or typed as an RGB hex code. The map shows each colour as the theme in use will draw it, because the light theme darkens the colours of the tags and the dark theme lightens them.

### Repetition, times and dates

A task can repeat daily, weekly, monthly or yearly, at a set time or at any time. On the clock, the morning is on the inner dial and the afternoon on the outer one. Times can also be typed, as `7h`, `07h30` or `07:30`. Dates are typed as `YYYY/MM/DD` or chosen on the mini calendar.

### Calendar

The month shows the names of the tasks of each day, as many as its height allows, and a dot at the top right for those that can be done at any time. When the days are too small for names, every task is a dot. A `+N` marker counts the rest.

The week and today run from 00h00 to 23h59 and scroll: the week opens an hour before its first task, and today an hour before the current time, which has a red line. Each task is a block in the colour of its tag. Up to four that overlap share the width. One that is too narrow for its name shows only its colour, and pressing it opens the task. The one that starts first is on the left; among those that start at the same time, the longest comes first, followed by the most recently created. A `+N` marker opens the list for the day.

On a phone, a sideways swipe moves to the tab beside the current one. In a week that does not fit the screen, the grid moves first and the tab changes at its first or last day; a swipe on the title or on the names of the days always changes the tab.

### Cancelling and filtering

"Cancel task", in the editor, removes a task from the list and the calendar without deleting it. It moves to the end of the Completed tab, where its circle resumes it.

The funnel button chooses which tags appear in the lists and the calendar, four per page, with a search box. All tags are shown again when the app is reopened, and exports always include everything.

### Wrapped

The Wrapped tab shows the year in figures, with arrows to move to other years. It has a ring by state (repeating tasks count as "Routines"), the months, the tags and hours of the year, the days of the week, the routines and fun facts. It follows the tag filter. A deleted task is still counted in the ring and under "Deleted", only as a number; it is left out while the filter is on. Hours come from "Time required" or, without it, from the interval within the same day.

"Month by month" measures each month in four ways, with the tags of the chosen month beside it, the one with the most hours first:

- Created: what was created in that month, and the time it requires.
- Done: what was completed in that month. Each step counts apart from its task, in the month in which it was ticked, and unticking it takes its hours back. Completing a task adds only what its steps had not counted yet.
- Overdue: what was not ready by a deadline in that month, whether or not it was completed later, and the repetitions missed.
- Time spent: the same hours as Done, with the wheel divided by time and not by number.

Fun facts hold short figures (record day, streak, punctuality and so on) and six rankings of up to five places: the busiest and the freest months, the months with the most late finishes and with the most left undone, and the days of the week on which the most is completed and the most is late.

### Widgets

![The widgets, in the dark and light themes](docs/widgets.png)

On Android, hold a finger on an empty part of the home screen, choose Widgets and look for Calma. They follow the theme of the app.

| Widget | Size | What it shows |
|---|---|---|
| Tasks by tag | 2×2 | a wheel of what is left to do, with one green slice per tag |
| To-do list | 2×3, any height | the tasks by deadline; the circle ticks one, and touching it again undoes it |
| Next 7 days | 4×1, any height | an area for each task in the colour of its tag, with its hour, starting with today; from about 180 dp of height, its name too |
| This month | 4×2, any height | an area for each task from the 1st of the month, with seven days to a line; on past days, what was done, fainter |
| Tasks today | 1×1 | how many are left today |
| From Wrapped | 2×2 | one of the good figures of the year, which changes through the day |

A "+" means that more tasks exist than fit. No launcher blurs the wallpaper behind a widget, so the glass is only tinted. The widgets are redrawn when you leave the app, after a tick, and once an hour.

### Theme and zero mode

The sun or moon button changes the theme. Zero mode, on computers, is turned on in "Settings and about": the app then quits when it loses focus.

### Keyboard

| Key | Action |
|---|---|
| `N` | New task |
| `1` `2` `3` `4` `5` `6` | Tasks, Completed, Month, Week, Today, Wrapped |
| `T`, `←` `→` | Today; previous and next month, week or year |
| `Ctrl+S`, `Esc` | Save; go back |
| On a step: `Enter`, `Delete`, `Alt+↑` `Alt+↓` | Edit (`Tab` moves from the name to the time), delete, move |
| On the colour map: `←` `→` `↑` `↓` | Change the colour |

## Data, backups and several devices

Everything is kept in one JSON file, which is written atomically:

| System | File |
|---|---|
| Linux | `~/.local/share/calma/tarefas.json` |
| macOS | `~/Library/Application Support/calma/tarefas.json` |
| Windows | `%APPDATA%\calma\tarefas.json` |
| Android | the private folder of the app (uninstalling deletes it) |
| iPhone | the private folder that the app shares with its widgets |

The file name is the Portuguese word for "tasks". It has been kept so that data from earlier versions still loads.

The file is not encrypted. See [PRIVACY.md](PRIVACY.md), [SECURITY.md](SECURITY.md) and [Encrypting task contents](#encrypting-task-contents).

The `CALMA_FILE` variable changes the path. If the file is damaged, the app keeps it as `tarefas.damaged-<time>.json` and starts empty. If the file cannot be read, nothing is written during that session.

### Import and export

Open "Settings and about", then "Import and export".

To import, put the `.ics` file, or a Calma `.json` file, in the downloads folder and tap its name; on a computer you can also type the path. On Android the folder is `Android/media/app.calma.todo`, and on iPhone the Calma folder of the Files app. By default, importing only adds: it changes and deletes nothing that you already have, and the same event is not added twice. Past events are left out unless you choose to bring them in as done.

"Replace all" works only with a Calma `.json` file and makes the device an exact copy of it, including deletions and the count of deleted tasks. It asks for confirmation and first saves your data to `calma-before-<time>.json` in the import folder. Replacing with that file takes you back.

".ics calendar" exports the dated tasks for use in another calendar. It is a copy made at that moment, without synchronisation. Steps go in the description of the event; colours and the time of each step are not included. "All .json" exports a complete copy.

### Several devices

Calma does not synchronise on its own. To move from one device to another, export with "All .json" on one and import the file on the other with "Replace all". Use one device at a time, because changes made only on the receiving device are lost (they remain in the `calma-before` copy). Use the same version on both, because an older version that saves the file discards the fields it does not know.

On Android, exports go to `Download`, and a file to be imported must be in `Android/media/app.calma.todo`.

Between two computers, you can also keep `tarefas.json` in a synchronised folder (with Syncthing, for example) and point `CALMA_FILE` to it on both. On Windows, use `setx CALMA_FILE "C:\Users\you\Sync\tarefas.json"`. On Linux and macOS, define the variable in whatever starts the app; a symbolic link does not work, because the app replaces it when saving. Close the app on one computer before opening it on the other.

## Android

### On a computer, with Android Studio

1. In the SDK Manager, install the Android 15 platform (API 35), Build-Tools, NDK (Side by side) r30 or newer and Platform-Tools. This is where you accept the licences.
2. Define `ANDROID_HOME`, `ANDROID_NDK_ROOT` and `KOTLIN_HOME` (the unpacked [Kotlin compiler](https://github.com/JetBrains/kotlin/releases)), and have a JDK 17 (`javac` and `keytool`).
3. Run `make android` to create `target/release/apk/calma.apk`. `make android-install` sends it to a phone connected by USB.

This APK is signed with the debug key of your computer. It can be installed, but it cannot be published on the Play Store.

### On the phone, without a cable (GitHub and Termux)

Calma is an ordinary Android app, so there is no server to host. GitHub builds the APK inside the Docker image of the project, Termux downloads it and Android installs it. Afterwards the app opens from its icon, without Termux or an Internet connection. (Docker does not run in Termux on a phone without root access.)

You need a GitHub account and [Termux from F-Droid](https://f-droid.org/packages/com.termux/).

```sh
pkg update && pkg install git gh openjdk-17
termux-setup-storage                          # gives access to Downloads
gh auth login -s workflow
gh repo clone Nellrin/calma && cd calma    # your repository
sh scripts/install-termux.sh
```

If the repository is not yours, fork it on the GitHub website, enable Actions on the tab of that name in your fork, and clone it with `git clone` (the script needs to be able to push).

The script creates your signing key (`~/calma.keystore`, also stored as a secret of the repository), requests the build and opens the installer. The first time, Android asks you to allow Termux to install apps. To update, run `git pull` and then the script again.

The build uses the Android SDK on the GitHub machine. Running it means using the SDK under [its terms](https://developer.android.com/studio/terms), and that decision is yours.

Keep `~/calma.keystore`. Without the same key Android does not update the app, and uninstalling the app deletes your tasks. The password of the key is the standard one (`android`), so the key is protected only by keeping the file in your own hands.

From 2027, Android will require an extra step to install apps from unregistered developers ([developer verification](https://developer.android.com/developer-verification)).

### With Docker

A windowed app does not run inside Docker. Docker only builds it, and the result goes to `dist/`.

- `make docker-linux` builds the Linux binary (glibc 2.36 or newer).
- `make docker-windows` builds `calma.exe`.
- `make docker-android` builds the APK, on Linux only, using your SDK and NDK.

## iPhone

This version is experimental: it is built by GitHub, on request, and has never run on a device. It needs iOS 17 or newer.

1. On the Actions tab, open "iPhone", choose "Run workflow" and download `calma-ios` when it finishes. On a Mac with Xcode and [XcodeGen](https://github.com/yonaskolb/XcodeGen), `make ios` creates the same `dist/calma-ios.ipa`.
2. Install it with a tool that signs it with your own Apple account, such as [AltStore](https://altstore.io). With a free account, Apple makes it expire after 7 days and the tool renews it.

Exports and files to import go in the Calma folder of the Files app.

iOS has no 1×1 or 4×1 widgets, and its widgets do not scroll. "Tasks today" is therefore a circle for the Lock Screen (or a small square), "Next 7 days" has the medium and the large sizes, and the list shows only the tasks that fit.

## Development

### Setting up

1. Install [Rust](https://rustup.rs) 1.95 or newer, with `rustfmt` and `clippy`.
2. On Linux and macOS, run `make deps`. On Windows, install the Visual Studio Build Tools.
3. Run `git clone https://github.com/Nellrin/calma.git && cd calma`.
4. Run `make check`, which should pass before you change anything.

| Command | What it does |
|---|---|
| `cargo run` | builds without optimisation and opens the app |
| `make run` | builds the release version and opens it |
| `make test` | runs the unit tests |
| `make check` | runs what GitHub checks: formatting, clippy, tests and shellcheck |
| `make licenses` | rebuilds `THIRD-PARTY.md` after a change of dependencies |

Without `make` (on Windows), three commands are equivalent to `make check`: `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked --lib`.

On Linux and macOS:

```sh
# Software rendering without optimisation is slow; this builds a fluid interface.
CARGO_PROFILE_DEV_OPT_LEVEL=2 cargo run
# Leaves your own tasks untouched.
CALMA_FILE=/tmp/calma-test.json cargo run
```

### Tests and resource use

The tests are at the end of the files in `src/`. They cover the model and repetition, the rules of each view, the Wrapped figures, import and export, file permissions, the filter, the clock and the colour contrast. The interface has no automated tests, so check it by hand at 1920×1080, 1040×700, 390×844 and 360×640, in both themes (the window does not shrink below 360×600).

While idle, the app must not wake up. To confirm this on Linux, leave the window open and untouched and run:

```sh
pid=$(pgrep -x calma)
grep -h ctxt_switches /proc/$pid/task/*/status    # before
sleep 20
grep -h ctxt_switches /proc/$pid/task/*/status    # the numbers must be the same
```

## Architecture

Every tap follows the same path:

```text
ui/*.slint  ── callback (Act, Form, Picker, Ask, Stats) ──►      src/app.rs
src/app.rs  ── changes the Store and saves (src/storage.rs) ──►  refresh()
refresh()   ── src/view.rs and src/wrapped.rs ──►                rows, cells and bars
            ── properties of the globals (ui/data.slint) ──►     Slint redraws
```

The `Store` is the single source of truth. The screen is rebuilt from it, and only for the view that is open. The editor works on a draft (`Draft`) until Save is pressed. There are no repeating timers, and the app starts no threads of its own.

### Rust

| File | Contents |
|---|---|
| `src/main.rs`, `src/lib.rs` | Start-up (`android_main` on Android) |
| `src/model.rs` | `Store`, `Task`, `Step`, repetition and dates, with no interface code |
| `src/app.rs` | Callbacks, editor, clock, questions, import and export, focus |
| `src/view.rs` | What each screen shows |
| `src/stats.rs`, `src/wrapped.rs` | The figures and sentences of Wrapped |
| `src/filter.rs` | Tag filter |
| `src/clock.rs` | Geometry of the clock |
| `src/glass.rs` | The glass wheels, of Wrapped and of the widgets |
| `src/storage.rs` | The data file: atomic writes, owner-only access, a single instance |
| `src/import.rs`, `src/ics.rs` | Import (with limits) and `.ics` export |
| `src/system.rs` | System folders and returning memory |
| `src/widget.rs` | What the phone widgets show, drawings included (`CALMA_SHOTS=<folder> cargo test widget` saves them as pictures) |
| `src/contrast.rs` | A test that reads the colours in `ui/theme.slint` |

### Phones

The screens are the same Slint interface everywhere. What only the phone can do is written in its own language, and asks `src/widget.rs` for everything through a single function, with JSON in and JSON or a PNG out.

| Folder | Contents |
|---|---|
| `packaging/android/kotlin` | The Android widgets, in Kotlin, and the refresh when the app is left |
| `packaging/android/res`, `AndroidManifest.xml` | Their layouts, sizes and names |
| `packaging/ios/App`, `Widgets`, `Shared` | The iPhone start-up and widgets, in Swift (Apple accepts no other language for widgets) |
| `packaging/ios/project.yml` | The Xcode project, generated by XcodeGen |

A widget writes the same file as the app. The app reads it again when it comes back to the front, if its date has changed.

### Interface

| File | Contents |
|---|---|
| `ui/app.slint` | Window, tabs, keyboard, settings |
| `ui/data.slint` | Everything that passes between Rust and the interface (the globals) |
| `ui/theme.slint` | Palette, fonts and icons |
| `ui/widgets.slint` | Buttons, fields, dialogs |
| `ui/timeline.slint`, `calendar.slint`, `wrapped.slint` | The views |
| `ui/editor.slint`, `pickers.slint` | Editor, clock, mini calendar and colour map |
| `ui/filter.slint`, `import.slint` | The filter and import dialogs |

| Global | Purpose |
|---|---|
| `Data` | What the screen in view shows |
| `Act` | Actions outside the editor |
| `Form` | The editor of a task |
| `Picker` | Mini calendar and clock |
| `Ask` | Questions and notices |
| `Stats` | Wrapped |

### The task file

```json
{
  "tasks": [
    {
      "id": 1,
      "name": "Water the plants",
      "tags": ["Home"],
      "start": "2026-12-01T08:00:00",
      "repeat": { "At": "08:00:00" },
      "every": "Week",
      "weekdays": 5,
      "steps": [{ "title": "Balcony", "minutes": 20, "done": null, "steps": [] }],
      "since": "2026-12-01"
    }
  ],
  "tag_colors": { "Home": 11576528 },
  "next_id": 1,
  "light": false,
  "deleted": { "2026": [3, 1, 0, 0, 0] }
}
```

- `repeat` is `"Never"`, `"Anytime"` (once in the day) or `{"At": "HH:MM:SS"}`. `every` is `Day`, `Week`, `Month` or `Year`, and `interval` says how many of them pass between repetitions (0 counts as 1).
- `weekdays` has one bit per day, starting on Monday (5 means Monday and Wednesday).
- `minutes`, in a task or a step, is the time required; 0 means that none was given.
- `done`, `created`, `cancelled`, `history` and `since` hold dates in the form `YYYY-MM-DD`.
- `tag_colors` holds each colour as `0xRRGGBB` written in decimal.
- `deleted` gives, for each year, how many deleted tasks were completed, to do, routines, overdue and cancelled, in that order. It holds nothing of their content.

The full list of fields is in `Store` and `Task`, in `src/model.rs`. Three rules protect the files of existing users:

1. A new field needs a default value (`#[serde(default)]`, which `Store` and `Task` already have), so that old files still open.
2. Do not change the meaning or the name of a field. To accept an old name, use `#[serde(alias)]`.
3. An old version discards, on saving, the fields it does not know. Record each new field in the `CHANGELOG`.

### Recipes

To add a field to a task (a priority, for example):

1. In `src/model.rs`, add the field to `Task`, with a test.
2. In `ui/data.slint`, add the property to `Form`, and in `ui/editor.slint`, add the control.
3. In `src/app.rs`, fill it in `open_editor`, read it in `read_form` and add it to `fingerprint()`. Without this, the app does not notice the unsaved change.
4. In `src/import.rs`, set limits for it in `json` and `copy`, and update `src/ics.rs` if it is exported.
5. Show it in `src/view.rs` and, if it makes sense, count it in `src/stats.rs`.

For a button or action, add a `callback` to `Act` (`ui/data.slint`) and an `on!` block in `wire()` (`src/app.rs`) that changes the `Store` and calls `save` and `refresh`.

For a new view, add a value of `Data.view`, the tab and key in `ui/app.slint`, a branch in `refresh()` and the function that builds its contents.

### Project rules

- While idle, the app does nothing: no polling, continuous animations or repeating timers.
- Rendering is done in software, without a GPU, so avoid heavy effects. The glass is made of gradients (`Pane` in `ui/theme.slint`); nothing is blurred.
- `Cargo.lock` pins the `blocking` crate at 1.6.2, because 1.7.0 leaves a thread waking twice a second. Measure before upgrading it.
- Data comes first: save atomically, never overwrite a file that was not read, and ask for confirmation before anything that destroys data.
- Treat an imported file as hostile, with limits on sizes, counts and dates.
- Whatever can be done with the mouse can also be done with the keyboard, and whatever can be clicked has a name for screen readers (`accessible-label`).
- Colours come only from the palette in `ui/theme.slint` (the chart greens are the exception), and the light theme uses no black. `make test` checks the contrast.
- All text is written in formal British English. Dates are typed as `YYYY/MM/DD`, the lists write them out ("5 January"), and times are written as `07h00`.
- Add a dependency only if it saves a large amount of code, and then run `make licenses`.
- Keep the Slint attribution in "Settings and about" (see [Licence](#licence)).

## Contributing

1. Open an issue describing what you intend to do, or choose one of the [Future implementations](#future-implementations).
2. Fork the repository and create a branch with `git switch -c your-improvement`.
3. Change as little as possible while solving the whole problem, with a test for new logic.
4. Run `make check`.
5. Open a pull request. GitHub runs the Tests workflow (for a first contribution, the owner of the repository may have to authorise it).
6. After review, and with the tests passing, the change is merged into `main`.

Do not report a security flaw in an issue; see [SECURITY.md](SECURITY.md). By proposing code, you agree that it is licensed under Apache-2.0 (section 5 of the licence).

## Publishing a release

### The first time

1. Fill in the two placeholders in square brackets, your GitHub user name (USERNAME) and your own name (AUTHOR). On Linux, in the project folder:

   ```sh
   grep -rlI --exclude-dir=.git --exclude-dir=target -e '\[USERNAME\]' -e '\[AUTHOR\]' . |
     xargs sed -i -e 's/\[USERNAME\]/your-username/g' -e 's/\[AUTHOR\]/Your Name/g'
   ```

   On macOS, use `sed -i ''` instead of `sed -i`.

2. Push and publish, with `git` and the [GitHub CLI](https://cli.github.com):

   ```sh
   gh auth login -s workflow
   sh scripts/publish.sh public      # or: private
   ```

   The script creates the `calma` repository, then pushes the code and the tag `v<version in Cargo.toml>`. GitHub builds for Linux, Windows and macOS and publishes the release. Do not upload the files by dragging them onto the GitHub page: hidden folders such as `.github` are easily left out, and without them nothing is built.

3. On the GitHub website (optional but recommended), turn on private vulnerability reporting under Settings, then Code security. Under Settings, then Rules, require the Tests to pass before anything is merged into `main`.

The APK is included in a release only if the repository already has the `CALMA_KEYSTORE` secret, which is your signing key in base64. To have it from the first release, create the repository and the secret before running `publish.sh` (this needs a JDK, for `keytool`):

```sh
git init -b main
git add -A && git commit -m "Initial release of Calma"   # set user.name and user.email in git first
gh repo create calma --public --source . --push
keytool -genkeypair -keystore ~/calma.keystore -storepass android -keypass android \
  -alias androiddebugkey -dname "CN=Calma" -keyalg RSA -keysize 2048 -validity 10000
base64 ~/calma.keystore | gh secret set CALMA_KEYSTORE
sh scripts/publish.sh public
```

Keep a copy of `~/calma.keystore` somewhere other than this computer, and never put it in the repository.

### Later releases

1. Change `version` in `Cargo.toml` and run `cargo check`. `Cargo.lock` has to change with it, because GitHub builds with `--locked`.
2. Write the section in `CHANGELOG.md` and merge everything into `main`.
3. Create and push the tag:

   ```sh
   git switch main && git pull
   git tag v2.8.0 && git push origin v2.8.0
   ```

A tag that does not match `Cargo.toml` publishes nothing. Do not reuse a number: if a release turns out badly, publish the next one. In the meantime, you can mark the previous release as "latest" on the releases page (the installers follow it), bearing in mind that an old version discards the new fields of the file.

### What GitHub runs

| File in `.github/workflows/` | When | What it does |
|---|---|---|
| `ci.yml` (Tests) | pushes to `main`, pull requests, every Monday | formatting, clippy, tests, shellcheck, `cargo audit` |
| `release.yml` (Release) | a `v*` tag, or by hand without publishing | builds for Linux, Windows, macOS and Android; SHA-256 checksums; proof of origin; publishes |
| `android.yml` (APK) | by hand, or from Release | the APK, signed with your key |
| `ios.yml` (iPhone) | by hand | an unsigned `.ipa`, not part of the release |

Dependabot proposes updates to the libraries and actions (weekly) and to the Docker image (monthly). On one of its pull requests, check that the tests pass and run `make licenses`. For a new version of Slint, also look at the interface at the sizes given in [Tests and resource use](#tests-and-resource-use).

## Known limitations

- The app has only been tested on Linux. The widgets and the iPhone version have been checked piece by piece on a computer, never on a phone.
- The list widget opens the app only when touched outside the tasks, and shows no steps.
- The task file is not encrypted and there is no synchronisation.
- The binaries carry no publisher signature.
- "Add only" recognises the same task by its calendar identifier or, without one, by its name, dates and repetition, so a task renamed on one side is added again.
- In a repeating task, a step keeps only its last completion. If a repetition is left halfway, the time of its steps leaves Wrapped when they are ticked again.
- Task identifiers are consecutive numbers, so two devices can create the same one.
- There are no reminders, notifications, task search or undo.
- Android has no "Open with", so a file to be imported has to be in the folder of the app.
- The interface is available in English only.
- There is no ready-made binary for Linux on ARM (`make install` builds one).
- Repetitions in an `.ics` file that Calma cannot reproduce are imported only once.

## Licence

The code of Calma is licensed under the [Apache License 2.0](LICENSE). You may use, change and distribute it, including in closed products. Anyone who distributes it, with or without changes, must include the licence, keep the notice in the [NOTICE](NOTICE) file (the credit to the author) and mark the files that were changed.

Some parts have their own licences. Slint, the interface library, is used under its free [Royalty-free 2.0](https://slint.dev/terms-and-conditions) licence, which requires the attribution shown in "Settings and about" and does not cover embedded systems; GPL-3.0 and a paid licence are the alternatives. The fonts, Inter and (for the name of the app and the numbers of a widget) Fredoka Bold, are licensed under the OFL 1.1 ([Inter](assets/Inter-OFL.txt), [Fredoka](assets/Fredoka-OFL.txt)); both are reduced to the characters that Calma uses. The other libraries are listed in [THIRD-PARTY.md](THIRD-PARTY.md).

This is a summary and does not constitute legal advice.

## Future implementations

These are ideas for anyone who wishes to continue the work. None has been built, and what is proposed here is an untested starting point.

### Encrypting task contents

At present, `tarefas.json`, the exports and the copy made before replacing are plain text. The aim is that someone who copies the file or steals the disk cannot read it, without any fixed key in the code or the installer.

A possible approach:

- A random 256-bit key for each device, created at first launch and kept in the secret store of the system (Secret Service on Linux, Keychain on macOS, Credential Manager on Windows, Android Keystore). On a computer, the `keyring` crate is a candidate; on Android it is necessary to go through Java (JNI).
- Authenticated encryption of the whole file, for example XChaCha20-Poly1305 (`chacha20poly1305`), with a new nonce on each save and a header carrying the format version.
- A password (Argon2id) for exports, and for Linux systems without a secret store.

The files to change are `src/storage.rs` (reading and writing), `src/app.rs` (exports and the `calma-before` copy) and `src/import.rs` (reading encrypted copies).

Points of care:

- Migrate without loss: write the encrypted file, read it back and compare, and only then delete the plain text.
- A locked store or a missing key does not mean that the file is damaged. At present, a file that cannot be understood is set aside and the app starts empty. With encryption, the app has to stop and write nothing.
- Losing the key means losing the tasks, so offer a password-protected export at once.
- Encryption protects a copied file. It gives no protection against a program running under your account.
- When `CALMA_FILE` is shared between devices, one key per device is not enough.

The work is complete when there are tests for a round trip, for a wrong key (nothing changes on disk) and for migration, and when `PRIVACY.md` and `SECURITY.md` describe what changed.

### Multi-device synchronisation

At present this is done by hand (export, then "Replace all") or with a `CALMA_FILE` in a shared folder, using one device at a time.

One approach that needs no server is a folder synchronised by [Syncthing](https://syncthing.net) (on Android, Syncthing-Fork, because the official app has been discontinued) with one file for each device. Each device writes only to its own file, so no conflicting files arise. On opening and on regaining focus, it reads the files of the others and merges them.

The model lacks the following:

1. Unique identifiers (random, 128 bits) in place of consecutive numbers.
2. The time of the last change for each task, or each step, so that steps ticked on both sides are not lost.
3. A record of deletions, holding only the identifier and the day. The current counter says how many tasks were deleted without saying which ones, so a task deleted on one side would return from the other.
4. A rule for conflicts (the most recent change wins and the losing one is kept in a copy), bearing in mind that clocks may be wrong.

Points of care:

- The app stays dormant, with no services or file watchers. It reads only on opening and on coming back to the front.
- On Android, access to the shared folder (the Storage Access Framework or the file permission) remains to be confirmed. The app already reloads the file on return, for the widgets.
- If this is combined with encryption, the devices need the same key or password.

The work is complete when there are tests with conflicts (edits on both sides, deletion against editing, steps), and when merging A with B gives the same result as merging B with A, with no change the second time.

### Other ideas

- An "Update" import that replaces tasks with the same identifier and leaves the others alone (this needs unique identifiers).
- Reminders through the system scheduler (`systemd`, Task Scheduler, `AlarmManager`), so that the app does not have to keep running.
- Task search, and undo after deleting or completing.
- On Android, "Open with" and the system file picker.
- Other languages (the `@tr()` macro of Slint, and the sentences built in Rust).
- Tests on real devices and with screen readers.
- Signed binaries on Windows and macOS (this involves accounts and costs).
- Replacing `chrono` and `chrono-tz`, which RustSec marks as unmaintained (RUSTSEC-2026-0543 and RUSTSEC-2026-0555), with `jiff`, for example.
