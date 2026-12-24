# Privacy

Calma collects nothing. It has no accounts, telemetry, advertising or crash reports, and it does not connect to the Internet. Your tasks do not reach the people who wrote or published the app.

## What data exists and where it is kept

The data consists of what you write (tasks, descriptions, steps, dates, repetitions, times required, and tags with their colours), the identifiers of the events you import, the days on which you completed, created or cancelled each item (these feed the Wrapped tab), the number of tasks you have deleted per year and state (numbers only) and three preferences (theme, order of the list and zero mode). All of it is stored in a single JSON file on your device, without encryption.

| System | File |
|---|---|
| Linux | `~/.local/share/calma/tarefas.json` |
| macOS | `~/Library/Application Support/calma/tarefas.json` |
| Windows | `%APPDATA%\calma\tarefas.json` |
| Android | the private folder of the app |
| iPhone | the private folder that the app shares with its widgets |

If you keep sensitive data (for example, about health or about other people), turn on the disk encryption of your device.

## Copies outside the file

The widgets show tasks on the home screen of the phone, where anyone who sees the screen can read them. They exist only if you add them.

Exports (`.ics` and `.json`) are written only when you ask for them, to the downloads folder (`Download` on Android, the Calma folder of the Files app on iPhone). They are not encrypted.

Before "Replace all", the app saves your previous data to `calma-before-<time>.json` in the import folder (the downloads folder on a computer, `Android/media/app.calma.todo` on Android, the Calma folder of the Files app on iPhone). That copy is not encrypted and is not deleted automatically.

Any system backups that you have turned on will include the file. On Android, the automatic backup to your Google account may include the data of the app, and Calma cannot turn it off. If you do not want it, turn it off in the Android settings.

Importing an `.ics` or `.json` file only reads the file that you chose.

## Your rights (GDPR)

All the data is in your hands, so you exercise your rights in the app itself.

For access and portability, open "Settings and about", then "Import and export". "All .json" exports everything, and ".ics calendar" exports the dated tasks in a format that other calendars read. To rectify data, edit the task.

To erase data, delete tasks in the app (their content disappears and only a count per year remains, with no name or tags), or delete the file listed above together with any exports and backups. On Android, uninstalling the app deletes its data from the phone.

Downloading the app from GitHub is subject to the [GitHub privacy statement](https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement).

This text describes what the app does and does not constitute legal advice. If you distribute the app within an organisation, confirm it with whoever is responsible for data protection.
