# Todorust

A native macOS client for Todoist, written in Rust on [NSH](https://nsh.dev) (AppKit). It is an independent
project, not affiliated with Doist.

[![Release](https://img.shields.io/github/v/release/dicka88/todorust)](https://github.com/dicka88/todorust/releases/latest)
![macOS](https://img.shields.io/badge/macOS-Apple%20silicon%20%7C%20Intel-black?logo=apple)
![Rust](https://img.shields.io/badge/Rust-2024-orange?logo=rust)

<img src="docs/screenshots/today-light.png" alt="Today view, light theme" width="100%">

## Screenshots

| | |
| --- | --- |
| <img src="docs/screenshots/today-dark.png" alt="Today, dark theme" width="100%"><br>Today, dark theme | <img src="docs/screenshots/upcoming-light.png" alt="Upcoming" width="100%"><br>Upcoming |
| <img src="docs/screenshots/board-light.png" alt="Board layout" width="100%"><br>Board layout | <img src="docs/screenshots/calendar-dark.png" alt="Month calendar" width="100%"><br>Month calendar |
| <img src="docs/screenshots/quick-add-light.png" alt="Quick add" width="100%"><br>Quick add | <img src="docs/screenshots/details-dark.png" alt="Task details" width="100%"><br>Task details |
| <img src="docs/screenshots/settings-light.png" alt="Themes" width="100%"><br>Themes | <img src="docs/screenshots/small-today.png" alt="Small window" width="60%"><br>Small window |

All screenshots show the built-in sample data.

## Download

Get `Todorust-macos-universal.zip` from the [latest release](https://github.com/dicka88/todorust/releases/latest),
unzip it and move `Todorust.app` to Applications.

The app is signed ad hoc and not notarized by Apple, so macOS blocks the first launch. Allow it under
**System Settings → Privacy & Security → Open Anyway**, or remove the quarantine flag:

```sh
xattr -dr com.apple.quarantine /Applications/Todorust.app
```

The app asks for your API token on first launch (Todoist: Settings → Integrations → Developer).

## Build from source

Needs Rust 1.85 or newer. Packaging and the window tests also need the [NSH CLI](https://nsh.dev).

```sh
cargo run                    # the app; asks for your API token (Todoist: Settings → Integrations → Developer)
TODORUST_DEMO=1 cargo run    # the app on built-in sample data, without an account
nsh package --target macos --arch universal --sign -   # the app bundle, in .nsh/out
```

The token is kept in the macOS Keychain, the synced data in `~/Library/Application Support/dev.nsh.todoist`.

## What it does

- **Views**: Inbox, Today, Upcoming, Filters & Labels, Reporting (what was completed), nested projects, labels and favorites.
- **Layouts**: list, board and month calendar, under Display. A project starts in the layout it has in Todoist. Each view remembers its own grouping, sorting and filtering, and
  whether its completed tasks show.
- **Quick add** in English and Indonesian: `Rapat tim besok jam 9 p1 @focus selama 30 menit #Studio /Doing {5 jan}`,
  with suggestions for projects, sections and labels.
- **Tasks**: sub-tasks, sections, priorities, labels, dates, repeating dates, deadlines, durations, comments.
- **Filters**: saved ones and ad-hoc ones in ⌘K, such as `(today | overdue) & p1`, `##Work & no date`, `/Doing, @focus`.
- **Task details** open in a dialog and save by themselves; what the server refuses stays in the fields, to try again.
- **Editing**: drag and drop, context menus, multi-select, undo, and Todoist's own keyboard shortcuts (`?` lists them).
- **Daily goal**, the one of your Todoist account, and a chart of the last seven days.
- **Settings** (⌘,): seven themes, light and dark; home view, Dock number and what the sidebar shows; the daily goal; reminders
  and notifications. A theme follows the one of your account only with "Sync theme" on.
- **Reminders** of tasks with a time, from Todorust itself while it is running. Off until you turn them on.
- **Menu bar** with every main command, and **Performance** (⌥⌘P): the processor, memory and disk use of the app.
- **Small windows**, down to 480 × 520: the sidebar covers the list when it is opened, and task details take one column.
- **Account menu** at the foot of the sidebar: progress today, settings, printing the view (⌘P), sync and log out.

Not there: the table layout, the day and week calendars, sharing and assignees, custom reminders per task, integrations, templates, file attachments, and changes made while offline
(cached tasks can be read offline; a change that cannot be sent is rolled back with a message).

## Tests

```sh
cargo test                            # unit tests, and tests/e2e.rs: the whole app against an in-memory server
nsh test --target macos --headless    # starts it in a real window and takes pictures into screenshots/
```

No test can reach your account: each e2e test has a server, cache and token of its own, and under `nsh test` the app
always opens the sample data.

## Layout of the code

| Path | |
| --- | --- |
| `src/api` | The API client, its types, and the quick-add parser |
| `src/dates.rs`, `src/filter.rs`, `src/lists.rs` | Dates in words, filter queries, and what each view shows in which order |
| `src/state` | The app's state; `edits.rs` has every change to tasks, with its undo; `details.rs` the open task, which saves itself |
| `src/storage` | The cache (SQLite) and the Keychain |
| `src/prefs.rs`, `src/state/settings.rs` | What you chose about the app, and the settings of the account |
| `src/usage.rs` | What the app uses of the computer |
| `src/ui` | The views; `app_menu.rs` is the menu bar |
| `src/demo.rs`, `src/config.rs` | The in-memory server, and which server, cache and token to use |

The app's id stays `dev.nsh.todoist`, so that an existing token and cache still work.
