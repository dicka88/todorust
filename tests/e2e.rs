//! The whole app, driven as a user would, against the in-memory server.
//!
//! Every test has a server, a cache file and a token of its own: none of them can reach a real
//! account, the Keychain or the user's cache.

use std::time::Duration;

use todorust::config::{self, AppConfig, Printer};
use todorust::demo::DemoServer;
use todorust::state::{date_offset_ymd, today_ymd};
use todorust::App;
use nsh_core::element::{Component, Root};
use nsh_core::geometry::{point, px, size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::{DialogAnswer, DragOptions, Headless};

const PATIENCE: Duration = Duration::from_secs(8);

struct Session {
    app: Headless,
    server: DemoServer,
    config: AppConfig,
}

fn launch(config: &AppConfig) -> Headless {
    let config = config.clone();
    let root = Root::new::<App>(move || {
        // On the app's own thread, right before it mounts.
        config::install(config.clone());
        <App as Component>::Props::default()
    });
    Headless::start(EngineConfig {
        viewport: size(px(1280.0), px(1600.0)),
        environment: Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Default::default() },
        ..EngineConfig::new(root)
    })
    .expect("the engine starts")
}

impl Session {
    /// Signed in and synced, on Today.
    fn start() -> Self {
        Self::start_with(|_| {})
    }

    fn start_with(change: impl FnOnce(&mut AppConfig)) -> Self {
        Self::start_on(DemoServer::start(), change)
    }

    fn start_on(server: DemoServer, change: impl FnOnce(&mut AppConfig)) -> Self {
        let mut config = AppConfig::isolated(server.base_url(), Some("demo-token"));
        change(&mut config);
        let mut session = Self { app: launch(&config), server, config };
        session.sees("Write release notes");
        session
    }

    /// Whether a text, or an element by `id:`, is on screen.
    fn shows(&self, what: &str) -> bool {
        if what.starts_with("id:") {
            self.app.screen().count(what).is_ok_and(|n| n > 0)
        } else {
            self.app.shows(what)
        }
    }

    #[track_caller]
    fn sees(&mut self, text: &str) {
        self.until(&format!("`{text}` shows"), |s| s.shows(text));
    }

    #[track_caller]
    fn gone(&mut self, text: &str) {
        self.until(&format!("`{text}` is gone"), |s| !s.shows(text));
    }

    /// Waits for something on screen or on the server.
    #[track_caller]
    fn until(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        let end = std::time::Instant::now() + PATIENCE;
        while !done(self) {
            assert!(
                std::time::Instant::now() < end,
                "never happened: {what}\non screen: {:#?}\nrequests: {:?}",
                self.app.screen().texts(),
                self.server.log(),
            );
            self.app.wait(Duration::from_millis(40)).expect("the app runs");
        }
    }

    #[track_caller]
    fn press(&mut self, selector: &str) {
        self.app.press(selector).unwrap_or_else(|e| panic!("press {selector}: {e}"));
    }

    #[track_caller]
    fn type_in(&mut self, id: &str, text: &str) {
        self.app.type_text(id, text).unwrap_or_else(|e| panic!("type in {id}: {e}"));
    }

    #[track_caller]
    fn key(&mut self, key: &str) {
        self.app.press_key(key).unwrap_or_else(|e| panic!("press {key}: {e}"));
    }

    fn open(&mut self, nav: &str, title: &str) {
        self.press(&format!("id:{nav}"));
        self.until(&format!("{title} opens"), |s| s.title() == title);
    }

    fn title(&self) -> String {
        self.text_of("id:view-title")
    }

    fn text_of(&self, selector: &str) -> String {
        self.app.screen().match_texts(selector).unwrap_or_default().concat()
    }

    /// What an input holds.
    fn input(&self, selector: &str) -> String {
        self.app.screen().input_text(selector).ok().flatten().unwrap_or_default().to_owned()
    }

    #[track_caller]
    fn id(&self, content: &str) -> String {
        let task = self.server.task(content).unwrap_or_else(|| panic!("no task `{content}`"));
        task["id"].as_str().unwrap().to_owned()
    }

    fn field(&self, content: &str, key: &str) -> serde_json::Value {
        self.server.task(content).map(|t| t[key].clone()).unwrap_or_default()
    }

    fn due(&self, content: &str) -> String {
        self.field(content, "due")["date"].as_str().unwrap_or_default().to_owned()
    }

    #[track_caller]
    fn menu(&mut self, content: &str, path: &[&str]) {
        let row = format!("id:task-{}", self.id(content));
        self.app.right_click(&row).unwrap_or_else(|e| panic!("menu of {content}: {e}"));
        for item in path {
            self.sees(item);
            let item = format!("role:menuitem[{item}]");
            let item = if self.app.screen().count(&item).is_ok_and(|n| n > 0) {
                item
            } else {
                item.replace("menuitem", "menuitemcheckbox")
            };
            self.press(&item);
        }
    }

    /// Chooses from the menu at the foot of the sidebar.
    #[track_caller]
    fn account(&mut self, item: &str) {
        self.press("id:profile-btn");
        self.sees(item);
        self.press(item);
    }

    /// Chooses the layout of the view on screen.
    #[track_caller]
    fn layout(&mut self, name: &str) {
        self.press("id:view-options-btn");
        self.press(&format!("id:layout-{name}"));
        self.press("id:view-options-btn");
        self.gone("id:view-options-popover");
    }

    #[track_caller]
    fn open_task(&mut self, content: &str) {
        self.press(&format!("id:task-{}", self.id(content)));
        self.until("the details open", |s| s.input("id:inspector-title") == content);
    }

    /// Drags one element onto another: onto its middle, or `down` of its height.
    #[track_caller]
    fn drag(&mut self, from: &str, to: &str, down: f32) {
        let bounds = |s: &Self, selector: &str| {
            let layout = s.app.screen().layout(selector).expect(selector);
            layout.unwrap_or_else(|| panic!("{selector} is not laid out")).bounds
        };
        let (a, b) = (bounds(self, from), bounds(self, to));
        let by = point(
            b.origin.x + b.size.width * 0.5 - a.origin.x - a.size.width * 0.5,
            b.origin.y + b.size.height * down - a.origin.y - a.size.height * 0.5,
        );
        self.app.drag(from, by, DragOptions::default()).unwrap_or_else(|e| panic!("drag {from}: {e}"));
    }

    /// The tasks on screen, top to bottom.
    fn order(&self, contents: &[&str]) -> Vec<String> {
        let texts = self.app.screen().texts();
        texts.iter().filter(|t| contents.contains(t)).map(|t| (*t).to_owned()).collect()
    }
}

fn day(offset: i64) -> String {
    date_offset_ymd(offset)
}

#[test]
fn signs_in_with_a_token_and_out_again() {
    let server = DemoServer::start();
    let config = AppConfig::isolated(server.base_url(), None);
    let mut s = Session { app: launch(&config), server, config };
    s.until("the sign-in form shows", |s| s.shows("id:auth-token-input"));

    s.press("id:auth-submit-btn");
    s.sees("Enter your API token first.");
    s.type_in("id:auth-token-input", "wrong");
    s.press("id:auth-submit-btn");
    s.until("the token is refused", |s| {
        s.app.screen().texts().iter().any(|t| t.to_lowercase().contains("token") && t.contains("401"))
            || s.app.screen().texts().iter().any(|t| t.to_lowercase().contains("invalid"))
    });
    s.app.clear("id:auth-token-input").unwrap();
    s.type_in("id:auth-token-input", "demo-token");
    s.press("id:auth-submit-btn");
    s.sees("Write release notes");
    assert_eq!(s.config.tokens.load().unwrap().as_deref(), Some("demo-token"));

    s.app.on_dialog(|_| DialogAnswer::Press("Log out".into()));
    s.account("id:menu-log-out");
    s.until("the sign-in form is back", |s| s.shows("id:auth-token-input"));
    assert_eq!(s.config.tokens.load().unwrap(), None);
}

#[test]
fn today_shows_overdue_first_and_moves_it_to_today_without_losing_repetition() {
    let mut s = Session::start();
    for text in ["Today", "Overdue", "Send the invoice to Rara", "Water the plants", "45m"] {
        s.sees(text);
    }
    assert!(!s.shows("Book the dentist"));
    s.press("id:reschedule-overdue");
    s.gone("Overdue");
    s.until("the server has the new date", |s| s.due("Renew the domain") == today_ymd());
    assert_eq!(s.field("Water the plants", "due")["is_recurring"], true);
}

#[test]
fn quick_add_understands_natural_language() {
    let mut s = Session::start();
    s.key("q");
    s.sees("id:quick-add-modal");
    s.type_in("id:quick-add-title", "Rapat tim besok jam 9 p1 @focus selama 30 menit #Studio /Doing");
    s.sees("Detected:");
    s.press("id:quick-add-submit");
    s.until("the task is saved", |s| s.server.task("Rapat tim").is_some());
    let task = s.server.task("Rapat tim").unwrap();
    assert_eq!(task["due"]["date"], format!("{}T09:00:00", day(1)));
    assert_eq!(task["priority"], 4);
    assert_eq!(task["labels"][0], "focus");
    assert_eq!(task["duration"]["amount"], 30);
    assert_eq!((&task["project_id"], &task["section_id"]), (&"studio".into(), &"doing".into()));
}

#[test]
fn quick_add_completes_names_while_typing() {
    let mut s = Session::start();
    s.press("id:add-task-btn");
    s.type_in("id:quick-add-title", "Call Budi #Laun");
    s.sees("#Launch plan");
    s.app.submit("id:quick-add-title").unwrap();
    let typed = s.app.screen().input_text("id:quick-add-title").unwrap().unwrap_or_default().to_owned();
    assert_eq!(typed, "Call Budi #Launch plan ");
    s.app.submit("id:quick-add-title").unwrap();
    s.until("the task is saved", |s| s.field("Call Budi", "project_id") == "launch");
}

#[test]
fn the_inline_editor_stays_open_for_the_next_task() {
    let mut s = Session::start();
    s.open("nav-inbox", "Inbox");
    s.press("id:inline-add-trigger");
    for name in ["First idea", "Second idea"] {
        s.type_in("id:quick-add-title", name);
        s.app.submit("id:quick-add-title").unwrap();
        s.until("it is saved", |s| s.server.task(name).is_some());
        s.until("the editor is empty again", |s| {
            s.app.screen().input_text("id:quick-add-title").unwrap().unwrap_or_default().is_empty()
        });
    }
    s.sees("Second idea");
}

#[test]
fn completes_a_task_with_its_subtasks_and_undoes_it() {
    let mut s = Session::start();
    s.press(&format!("id:check-{}", s.id("Write release notes")));
    s.gone("Write release notes");
    s.sees("1 task completed");
    s.until("the server closed all three", |s| {
        s.server.is_completed("Write release notes") && s.server.is_completed("Take screenshots")
    });
    s.press("id:undo-btn");
    s.sees("Write release notes");
    s.until("the server reopened it", |s| s.server.task("Write release notes").is_some());
}

#[test]
fn completing_a_repeating_task_moves_it_to_the_next_date() {
    let mut s = Session::start();
    s.press(&format!("id:check-{}", s.id("Water the plants")));
    s.until("it moved to tomorrow", |s| s.due("Water the plants") == day(1));
    s.gone("Water the plants");
    s.press("id:undo-btn");
    s.until("it is due today again", |s| s.due("Water the plants") == today_ymd());
    assert_eq!(s.field("Water the plants", "due")["is_recurring"], true);
}

#[test]
fn deleting_waits_for_the_undo() {
    let mut s = Session::start();
    let id = s.id("Buy coffee beans");
    s.press(&format!("id:task-{id}"));
    s.until("the details open", |s| s.shows("id:inspector-pane"));
    s.press("id:inspector-menu");
    s.press("role:menuitem[Delete]");
    s.sees("1 task deleted");
    s.key("cmd+r");
    s.app.wait(Duration::from_millis(300)).unwrap();
    assert!(!s.shows("Buy coffee beans"), "a sync must not bring it back");
    s.press("id:undo-btn");
    s.sees("Buy coffee beans");
    assert!(s.server.task("Buy coffee beans").is_some());

    let mut s = Session::start_with(|c| c.undo_window = Duration::from_millis(200));
    s.menu("Buy coffee beans", &["Delete"]);
    s.until("the server deleted it", |s| s.server.task("Buy coffee beans").is_none());
}

#[test]
fn the_task_menu_schedules_prioritizes_labels_and_moves() {
    let mut s = Session::start();
    let task = "Buy coffee beans";
    s.menu(task, &["Priority", "Priority 1"]);
    s.until("P1", |s| s.field(task, "priority") == 4);
    s.menu(task, &["Labels", "waiting"]);
    s.until("labeled", |s| s.field(task, "labels").as_array().is_some_and(|l| l.len() == 2));
    s.menu(task, &["Move to", "Studio / Review"]);
    s.until("moved", |s| s.field(task, "section_id") == "review");
    s.menu(task, &["Schedule", "Tomorrow"]);
    s.until("rescheduled", |s| s.due(task) == day(1));
    s.gone(task);
    s.press("id:undo-btn");
    s.until("undone", |s| s.due(task) == today_ymd());
}

#[test]
fn a_task_is_copied_as_a_link_and_duplicated() {
    let mut s = Session::start();
    let id = s.id("Buy coffee beans");
    s.menu("Buy coffee beans", &["Copy link"]);
    s.until("the link is copied", |s| {
        s.app.screen().clipboard().is_some_and(|text| text.contains(&id))
    });
    s.menu("Buy coffee beans", &["Duplicate"]);
    s.until("there are two", |s| {
        let all = s.server.all("tasks");
        all.iter().filter(|t| t["content"].as_str().unwrap().contains("Buy coffee beans")).count() == 2
    });
}

#[test]
fn picks_and_types_dates() {
    let mut s = Session::start();
    let task = "Buy coffee beans";
    s.press(&format!("id:schedule-{}", s.id(task)));
    s.type_in("id:date-input", "bananas");
    s.sees("Not a date yet");
    s.app.clear("id:date-input").unwrap();
    s.type_in("id:date-input", "setiap senin jam 8");
    s.app.submit("id:date-input").unwrap();
    s.until("it repeats", |s| s.field(task, "due")["string"] == "every monday at 08:00");
    s.press("id:undo-btn");
    s.until("undone", |s| s.due(task) == today_ymd());

    s.press(&format!("id:schedule-{}", s.id(task)));
    s.press(&format!("id:pick-{}", today_ymd()));
    s.gone("id:date-dialog");
    s.press(&format!("id:schedule-{}", s.id(task)));
    s.press("id:date-tomorrow");
    s.until("tomorrow", |s| s.due(task) == day(1));
}

#[test]
fn filters_are_created_edited_and_deleted() {
    let mut s = Session::start();
    s.open("nav-filters", "Filters & Labels");
    s.press("id:add-filter-btn");
    s.type_in("id:editor-name", "Quiet work");
    s.type_in("id:editor-query", "##Studio & (@focus");
    s.sees("Missing )");
    s.type_in("id:editor-query", " | p1)");
    s.sees("Matches 4 tasks");
    s.press("id:editor-save");
    s.until("it opens", |s| s.title() == "Quiet work");
    s.sees("Pick a launch date");
    assert!(!s.shows("Plan the workshop"));

    s.open("nav-filters", "Filters & Labels");
    let id = |s: &Session| {
        let all = s.server.all("filters");
        all.iter().find(|f| f["name"] == "Quiet work").map(|f| f["id"].as_str().unwrap().to_owned())
    };
    let filter = id(&s).unwrap();
    s.press(&format!("id:filter-edit-{filter}"));
    s.app.clear("id:editor-query").unwrap();
    s.type_in("id:editor-query", "@focus, overdue");
    s.press("id:editor-save");
    s.gone("id:editor-dialog");
    s.press(&format!("id:filter-{filter}"));
    s.sees("overdue");
    s.sees("Renew the domain");

    s.open("nav-filters", "Filters & Labels");
    s.app.on_dialog(|_| DialogAnswer::Press("Delete".into()));
    s.app.right_click(&format!("id:filter-{filter}")).unwrap();
    s.sees("Delete filter…");
    s.press("Delete filter…");
    s.until("it is deleted", |s| id(s).is_none());
}

#[test]
fn labels_are_renamed_on_every_task() {
    let mut s = Session::start();
    s.open("nav-filters", "Filters & Labels");
    s.app.right_click("id:page-label-errand").unwrap();
    s.sees("Edit label…");
    s.press("Edit label…");
    s.app.clear("id:editor-name").unwrap();
    s.type_in("id:editor-name", "outside");
    s.press("id:editor-save");
    s.sees("id:page-label-outside");
    s.until("the server renamed it", |s| s.field("Book the dentist", "labels")[0] == "outside");
    // A favorite is in the sidebar too.
    s.app.right_click("id:page-label-outside").unwrap();
    s.sees("Add to favorites");
    s.press("Add to favorites");
    s.sees("id:fav-label-outside");
    s.open("fav-label-outside", "@outside");
    s.sees("Book the dentist");
}

#[test]
fn the_command_palette_runs_queries() {
    let mut s = Session::start();
    s.key("cmd+k");
    s.type_in("id:command-palette-input", "no date & @waiting");
    s.sees("Show the tasks this query matches");
    s.app.submit("id:command-palette-input").unwrap();
    s.sees("Collect feedback from testers");
    s.press("id:save-query-btn");
    s.sees("Add filter");
}

#[test]
fn display_options_apply_and_are_remembered_per_view() {
    let mut s = Session::start();
    s.open("project-studio", "Studio");
    s.press("id:view-options-btn");
    s.press("id:group-priority");
    s.press("id:sort-name");
    s.press("id:view-options-btn");
    s.gone("id:view-options-popover");
    s.sees("Priority 1");
    assert_eq!(
        s.order(&["Send the invoice to Rara", "Write release notes", "Plan the workshop"]),
        ["Send the invoice to Rara", "Write release notes", "Plan the workshop"]
    );
    s.open("nav-inbox", "Inbox");
    assert!(!s.shows("Priority 3"));

    // Another launch on the same data.
    s.app.wait(Duration::from_millis(300)).unwrap();
    s.app = launch(&s.config);
    s.sees("Write release notes");
    s.open("project-studio", "Studio");
    s.sees("Priority 1");
}

#[test]
fn drags_reorder_and_move_between_sections() {
    let mut s = Session::start();
    s.open("project-studio", "Studio");
    let (invoice, workshop) = (s.id("Send the invoice to Rara"), s.id("Plan the workshop"));
    let both = ["Send the invoice to Rara", "Plan the workshop"];
    assert_eq!(s.order(&both), both);
    s.drag(&format!("id:task-{workshop}"), &format!("id:task-{invoice}"), 0.2);
    s.until("the order changed", |s| s.order(&both) == ["Plan the workshop", "Send the invoice to Rara"]);
    s.until("the server has the order", |s| {
        s.field(both[1], "child_order").as_i64() < s.field(both[0], "child_order").as_i64()
    });
    s.drag(&format!("id:task-{invoice}"), "id:group-sec-review", 0.5);
    s.until("it changed section", |s| s.field(both[0], "section_id") == "review");
    s.drag(&format!("id:task-{invoice}"), "id:nav-inbox", 0.5);
    s.until("it changed project", |s| s.field(both[0], "project_id") == "inbox");
}

#[test]
fn the_board_moves_cards_between_columns() {
    let mut s = Session::start();
    s.open("project-studio", "Studio");
    s.layout("board");
    s.until("columns show", |s| s.shows("id:column-sec-doing"));
    let id = s.id("Plan the workshop");
    s.drag(&format!("id:task-{id}"), "id:column-sec-doing", 0.9);
    s.until("it moved", |s| s.field("Plan the workshop", "section_id") == "doing");
}

#[test]
fn the_calendar_moves_tasks_between_days_and_adds_on_a_day() {
    let mut s = Session::start();
    s.press("id:nav-upcoming");
    s.layout("calendar");
    let id = s.id("Buy coffee beans");
    s.until("its day shows", |s| s.shows(&format!("id:event-{id}")));
    // Another day of the same week row, so it is on screen in any month.
    let weekday = chrono::Datelike::weekday(&chrono::Local::now().date_naive());
    let other = day(if weekday == chrono::Weekday::Sun { -1 } else { 1 });
    s.drag(&format!("id:event-{id}"), &format!("id:cell-{other}"), 0.9);
    s.until("it moved", |s| s.due("Buy coffee beans") == other);
    s.press(&format!("id:cell-{other}"));
    s.type_in("id:quick-add-title", "Pack the car");
    s.app.submit("id:quick-add-title").unwrap();
    s.until("it is on that day", |s| s.due("Pack the car") == other);
}

#[test]
fn upcoming_reaches_beyond_a_week() {
    let mut s = Session::start();
    s.open("nav-upcoming", "Upcoming");
    s.sees("Book the dentist");
    s.sees("Plan the workshop");
    s.press("id:week-next");
    s.gone("Book the dentist");
    s.sees("Plan the workshop");
}

#[test]
fn works_from_the_keyboard() {
    let mut s = Session::start();
    s.key("g");
    s.key("i");
    s.until("Inbox opens", |s| s.title() == "Inbox");
    s.key("j");
    s.key("1");
    s.until("P1", |s| s.field("Renew the domain", "priority") == 4);
    s.key("j");
    s.key("x");
    s.key("j");
    s.key("x");
    s.sees("2 selected");
    s.key("e");
    s.until("both are done", |s| {
        s.server.is_completed("Book the dentist") && s.server.is_completed("Read the framework guide")
    });
    s.key("cmd+z");
    s.sees("Book the dentist");
}

#[test]
fn several_tasks_change_at_once() {
    let mut s = Session::start();
    s.app.hold_keys("cmd", true).unwrap();
    s.press(&format!("id:task-{}", s.id("Buy coffee beans")));
    s.press(&format!("id:task-{}", s.id("Renew the domain")));
    s.app.hold_keys("cmd", false).unwrap();
    s.sees("2 selected");
    s.press("id:bulk-schedule");
    s.press("id:date-tomorrow");
    s.until("both moved", |s| {
        s.due("Buy coffee beans") == day(1) && s.due("Renew the domain") == day(1)
    });
}

#[test]
fn subtasks_nest_fold_and_change_level() {
    let mut s = Session::start();
    s.open("project-studio", "Studio");
    s.sees("List the changes");
    let parent = s.id("Write release notes");
    s.press(&format!("id:fold-{parent}"));
    s.gone("List the changes");
    s.press(&format!("id:fold-{parent}"));
    s.sees("List the changes");

    s.menu("Take screenshots", &["Move up a level"]);
    s.until("it is a task", |s| s.field("Take screenshots", "parent_id").is_null());
    s.menu("Plan the workshop", &["Make a sub-task"]);
    let above = s.id("Send the invoice to Rara");
    s.until("it is a sub-task", |s| s.field("Plan the workshop", "parent_id") == above.as_str());
}

#[test]
fn edits_in_the_details_save_by_themselves() {
    let mut s = Session::start();
    s.press(&format!("id:task-{}", s.id("Buy coffee beans")));
    s.until("the details open", |s| s.shows("id:inspector-pane"));
    s.app.clear("id:inspector-title").unwrap();
    s.type_in("id:inspector-title", "Buy tea");
    s.type_in("id:inspector-description", "Green, loose leaf");
    s.app.clear("id:inspector-date").unwrap();
    s.type_in("id:inspector-date", "lusa");
    s.press("id:inspector-deadline-add");
    s.type_in("id:inspector-deadline", &day(5));
    // The last field is still being edited.
    s.press("id:inspector-next");
    s.until("it is saved", |s| {
        s.due("Buy tea") == day(2) && s.field("Buy tea", "deadline")["date"] == day(5)
    });
    assert_eq!(s.field("Buy tea", "description"), "Green, loose leaf");
    s.until("the other task shows", |s| s.input("id:inspector-title") == "Water the plants");
    assert!(!s.shows("id:error-banner"));

    // A pause in typing is enough, and so is Escape.
    s.type_in("id:inspector-description", "Not the cactus");
    s.until("the pause saved it", |s| s.field("Water the plants", "description") == "Not the cactus");
    s.type_in("id:inspector-description", " again");
    s.key("escape");
    s.gone("id:inspector-pane");
    s.until("Escape saved it", |s| s.field("Water the plants", "description") == "Not the cactus again");
    // Nothing else was touched.
    assert_eq!(s.field("Water the plants", "due")["string"], "every day");
}

#[test]
fn presses_in_the_details_save_at_once_and_undo() {
    let mut s = Session::start();
    s.press(&format!("id:task-{}", s.id("Buy coffee beans")));
    s.sees("id:inspector-pane");
    s.press("id:inspector-label-add");
    s.press("id:pick-@focus");
    s.key("escape");
    s.until("labels", |s| s.field("Buy coffee beans", "labels").as_array().is_some_and(|l| l.len() == 2));
    s.sees("id:inspector-label-focus");
    s.press("id:inspector-label-remove-errand");
    s.until("one label", |s| s.field("Buy coffee beans", "labels") == serde_json::json!(["focus"]));
    s.press("id:undo-btn");
    s.until("two again", |s| s.field("Buy coffee beans", "labels").as_array().is_some_and(|l| l.len() == 2));
    s.sees("id:inspector-label-errand");

    s.press("id:inspector-priority");
    s.sees("Priority 1");
    s.press("role:menuitemcheckbox[Priority 1]");
    s.until("the priority", |s| s.field("Buy coffee beans", "priority") == 4);
    s.press("id:inspector-move");
    s.type_in("id:picker-input", "review");
    s.app.submit("id:picker-input").unwrap();
    s.until("the section", |s| s.field("Buy coffee beans", "section_id") == "review");
    s.sees("Studio / Review");
}

#[test]
fn deadlines_are_read_in_words() {
    let mut s = Session::start();
    s.press(&format!("id:task-{}", s.id("Buy coffee beans")));
    s.sees("id:inspector-pane");
    s.press("id:inspector-deadline-add");
    s.type_in("id:inspector-deadline", "blah");
    s.app.submit("id:inspector-deadline").unwrap();
    s.sees("id:error-banner");
    assert!(s.field("Buy coffee beans", "deadline").is_null());
    s.app.clear("id:inspector-deadline").unwrap();
    s.type_in("id:inspector-deadline", "tomorrow");
    s.app.submit("id:inspector-deadline").unwrap();
    s.until("it is a day", |s| s.field("Buy coffee beans", "deadline")["date"] == day(1));
    s.key("escape");

    s.key("q");
    s.press("id:quick-add-more");
    s.type_in("id:quick-add-title", "Send slides");
    s.type_in("id:quick-add-deadline", "tomorr");
    s.sees("id:quick-add-deadline-hint");
    s.type_in("id:quick-add-deadline", "ow");
    s.gone("id:quick-add-deadline-hint");
    s.press("id:quick-add-submit");
    s.until("it is added", |s| s.field("Send slides", "deadline")["date"] == day(1));
}

#[test]
fn what_the_server_refuses_stays_typed() {
    let mut s = Session::start();
    s.open_task("Buy coffee beans");
    s.server.set_offline(true);
    s.type_in("id:inspector-description", "Two bags");
    s.press("id:inspector-next");
    s.sees("id:error-banner");
    s.server.set_offline(false);
    s.press("id:inspector-prev");
    s.until("it is still there", |s| s.input("id:inspector-description") == "Two bags");
    s.press("id:inspector-next");
    s.until("now it is saved", |s| s.field("Buy coffee beans", "description") == "Two bags");
}

#[test]
fn typing_after_add_task_goes_to_the_name() {
    let mut s = Session::start();
    s.key("j");
    s.key("a");
    s.sees("id:inline-add-card");
    for key in ["t", "e", "a"] {
        s.key(key);
    }
    s.until("it is typed", |s| s.input("id:quick-add-title") == "tea");
    assert!(!s.shows("id:date-dialog"));
    assert!(!s.server.is_completed("Send the invoice to Rara"));
    s.key("escape");
    s.gone("id:inline-add-card");

    // The dialogs that open on a letter, too.
    for (key, field) in [("t", "id:date-input"), ("v", "id:picker-input"), ("l", "id:picker-input")] {
        s.key(key);
        s.sees(field);
        s.key("z");
        s.until("it is typed", |s| s.input(field) == "z");
        s.key("escape");
        s.gone(field);
    }
}

#[test]
fn a_draft_survives_until_it_is_canceled() {
    let mut s = Session::start();
    s.key("q");
    s.type_in("id:quick-add-title", "A long thought");
    s.key("cmd+n");
    assert_eq!(s.input("id:quick-add-title"), "A long thought");
    s.key("cmd+1");
    s.app.wait(Duration::from_millis(100)).unwrap();
    assert_eq!(s.title(), "Today", "nothing moves behind a dialog");
    s.key("escape");
    s.gone("id:quick-add-modal");
    s.key("q");
    s.until("it is still there", |s| s.input("id:quick-add-title") == "A long thought");
    s.press("id:quick-add-cancel");
    s.gone("id:quick-add-modal");
    s.key("q");
    s.sees("id:quick-add-modal");
    assert_eq!(s.input("id:quick-add-title"), "");
}

#[test]
fn move_to_today_takes_only_what_shows() {
    let mut s = Session::start();
    s.key("f");
    s.type_in("id:search-input", "invoice");
    s.gone("Renew the domain");
    s.press("id:reschedule-overdue");
    s.until("it moved", |s| s.due("Send the invoice to Rara") == today_ymd());
    assert_eq!(s.due("Renew the domain"), day(-1));
    // The search stays behind with the view.
    s.open("nav-inbox", "Inbox");
    s.sees("Renew the domain");
    assert!(!s.shows("id:search-input"));
}

#[test]
fn the_arrows_choose_in_the_lists_that_search() {
    let mut s = Session::start();
    s.key("cmd+k");
    s.type_in("id:command-palette-input", "wo");
    s.key("down");
    s.app.submit("id:command-palette-input").unwrap();
    s.until("the second match opens", |s| s.input("id:inspector-title") == "Plan the workshop");
    s.key("escape");
    s.open("nav-inbox", "Inbox");
    s.key("j");
    s.key("y");
    s.sees("id:picker");
    s.key("down");
    s.key("down");
    s.key("up");
    s.app.submit("id:picker-input").unwrap();
    s.until("the second priority", |s| s.field("Renew the domain", "priority") == 3);
    s.gone("id:picker");
}

#[test]
fn the_cursor_goes_on_from_a_completed_task() {
    let mut s = Session::start();
    for key in ["j", "j", "j", "e"] {
        s.key(key);
    }
    s.until("the third is done", |s| s.server.is_completed("Write release notes"));
    s.key("1");
    s.until("the next one is highlighted", |s| s.field("Buy coffee beans", "priority") == 4);
    assert_eq!(s.field("Renew the domain", "priority"), 3);
}

#[test]
fn a_delete_outlives_the_app() {
    // Killed: the next start sends it.
    let mut s = Session::start();
    s.menu("Buy coffee beans", &["Delete"]);
    s.sees("1 task deleted");
    s.app.wait(Duration::from_millis(300)).unwrap();
    let Session { app, server, config } = s;
    drop(app);
    assert!(server.task("Buy coffee beans").is_some());
    let mut s = Session { app: launch(&config), server, config };
    s.sees("Write release notes");
    s.until("the server deleted it", |s| s.server.task("Buy coffee beans").is_none());
    assert!(!s.shows("Buy coffee beans"));

    // Undone: the next start leaves it alone.
    s.menu("Water the plants", &["Delete"]);
    s.press("id:undo-btn");
    s.sees("Water the plants");
    s.app.wait(Duration::from_millis(300)).unwrap();
    let Session { app, server, config } = s;
    drop(app);
    let mut s = Session { app: launch(&config), server, config };
    s.sees("Water the plants");
    s.app.wait(Duration::from_millis(500)).unwrap();
    assert!(s.server.task("Water the plants").is_some());

    // Quit: it is sent on the way out, and so is what is being typed.
    s.menu("Water the plants", &["Delete"]);
    s.press(&format!("id:task-{}", s.id("Renew the domain")));
    s.sees("id:inspector-pane");
    s.type_in("id:inspector-description", "Two years");
    s.app.quit_request().unwrap();
    s.until("the server deleted it", |s| s.server.task("Water the plants").is_none());
    s.until("the text is saved", |s| s.field("Renew the domain", "description") == "Two years");
    let end = std::time::Instant::now() + PATIENCE;
    while !s.app.quit() {
        assert!(std::time::Instant::now() < end, "the app never quit");
        s.app.wait(Duration::from_millis(40)).unwrap();
    }
}

#[test]
fn a_day_picked_in_upcoming_leaves_the_week_in_place() {
    let mut s = Session::start();
    s.open("nav-upcoming", "Upcoming");
    s.press(&format!("id:day-tab-{}", day(3)));
    s.gone("Buy coffee beans");
    s.sees("Book the dentist");
    s.press(&format!("id:day-tab-{}", today_ymd()));
    s.sees("Buy coffee beans");
    s.press("id:week-next");
    s.sees(&format!("id:day-tab-{}", day(7)));
    s.press("id:week-today");
    s.sees("Buy coffee beans");
}

#[test]
fn adds_subtasks_and_comments_in_the_details() {
    let mut s = Session::start();
    s.press(&format!("id:task-{}", s.id("Buy coffee beans")));
    s.until("the details open", |s| s.shows("id:inspector-pane"));
    s.type_in("id:inspector-new-subtask", "Compare prices");
    s.app.submit("id:inspector-new-subtask").unwrap();
    let parent = s.id("Buy coffee beans");
    s.until("it is saved", |s| s.field("Compare prices", "parent_id") == parent.as_str());
    s.type_in("id:inspector-new-comment", "The shop on the corner");
    s.app.submit("id:inspector-new-comment").unwrap();
    s.until("it is saved", |s| {
        s.server.all("comments").iter().any(|c| c["content"] == "The shop on the corner")
    });
    s.sees("The shop on the corner");
}

#[test]
fn projects_nest_and_are_created_under_others() {
    let mut s = Session::start();
    s.app.right_click("id:project-studio").unwrap();
    s.sees("Add sub-project…");
    s.press("Add sub-project…");
    s.until("the dialog opens", |s| s.shows("id:create-project-modal"));
    s.type_in("id:project-name", "Podcast");
    s.app.submit("id:project-name").unwrap();
    s.until("it opens", |s| s.title() == "Podcast");
    let projects = s.server.all("projects");
    assert_eq!(projects.iter().find(|p| p["name"] == "Podcast").unwrap()["parent_id"], "studio");
    s.press("id:fold-studio");
    s.gone("Launch plan");
}

#[test]
fn sections_are_added_and_renamed() {
    let mut s = Session::start();
    s.open("project-home", "Home");
    s.press("id:add-section-btn");
    s.type_in("id:new-section-name", "Garden");
    s.app.submit("id:new-section-name").unwrap();
    s.until("it is saved", |s| s.server.all("sections").iter().any(|x| x["name"] == "Garden"));
    s.sees("Garden");
    s.open("project-studio", "Studio");
    s.press("id:section-menu-review");
    s.press("role:menuitem[Edit section]");
    s.app.clear("id:section-name").unwrap();
    s.type_in("id:section-name", "Checking");
    s.app.submit("id:section-name").unwrap();
    s.until("it is renamed", |s| s.server.all("sections").iter().any(|x| x["name"] == "Checking"));
}

#[test]
fn the_account_menu_shows_who_and_how_far() {
    let mut s = Session::start();
    s.press("id:profile-btn");
    s.until("the account's name", |s| s.text_of("id:menu-name") == "Sari Demo");
    assert_eq!(s.text_of("id:menu-goal-line"), "1/5 tasks");
    s.sees("Just now");
    s.key("escape");
    s.gone("id:account-menu");

    // Completing counts at once; the server's number, on the next sync, is the same.
    s.menu("Buy coffee beans", &["Complete"]);
    s.until("it is done", |s| s.server.is_completed("Buy coffee beans"));
    s.press("id:profile-btn");
    s.until("one more is done", |s| s.text_of("id:menu-goal-line") == "2/5 tasks");
    s.press("id:menu-sync");
    s.press("id:profile-btn");
    s.until("still two", |s| s.text_of("id:menu-goal-line") == "2/5 tasks");
    s.press("id:menu-goal");
    s.until("Completed opens", |s| s.shows("id:completed-page"));
}

#[test]
fn settings_change_the_goal_of_the_account() {
    let mut s = Session::start();
    s.account("id:menu-settings");
    s.sees("sari@example.com");
    s.press("id:settings-productivity");
    s.press("id:settings-goal-more");
    s.until("the account has it", |s| s.server.daily_goal() == 6);
    assert_eq!(s.text_of("id:settings-goal"), "6");
    s.key("escape");
    s.gone("id:settings");

    // Changed elsewhere, it comes with the next sync.
    s.app = launch(&s.config);
    s.sees("Write release notes");
    s.key("o");
    s.key("s");
    s.press("id:settings-productivity");
    s.until("the account's goal", |s| s.text_of("id:settings-goal") == "6");

    s.server.set_offline(true);
    s.press("id:settings-goal-less");
    s.until("it says so", |s| s.shows("id:error-banner"));
    assert_eq!(s.text_of("id:settings-goal"), "6");
}

#[test]
fn prints_the_view_on_screen() {
    let mut s = Session::start();
    let Printer::Memory(sheets) = s.config.printer.clone() else { panic!("tests print to memory") };
    s.open("project-studio", "Studio");
    s.account("id:menu-print");
    s.until("it is printed", |_| sheets.lock().unwrap().len() == 1);
    let sheet = sheets.lock().unwrap()[0].clone();
    assert_eq!(sheet.title, "Studio");
    let doing = sheet.groups.iter().find(|g| g.title == "Doing").expect("the section");
    let lines: Vec<_> = doing.lines.iter().map(|l| (l.depth, l.text.as_str(), l.note.as_str())).collect();
    assert_eq!(lines[0], (0, "Write release notes", "Today 23:30 · P1 · @focus"));
    assert_eq!(lines[1].0, 1, "sub-tasks are indented: {lines:?}");

    s.press("id:nav-filters");
    s.sees("id:filters-page");
    s.key("cmd+p");
    s.sees("There are no tasks in this view to print.");
    assert_eq!(sheets.lock().unwrap().len(), 1);
}

#[test]
fn completed_shows_the_goal_and_reopens() {
    let mut s = Session::start();
    s.open_completed();
    s.sees("Pay the rent");
    assert_eq!(s.text_of("id:goal-progress"), "1 of 5");
    s.press("id:goal-more");
    s.until("the goal changed", |s| s.text_of("id:goal-progress") == "1 of 6");
    let rent = s.server.all("completed");
    let rent = rent.iter().find(|t| t["content"] == "Pay the rent").unwrap()["id"].clone();
    s.press(&format!("id:reopen-{}", rent.as_str().unwrap()));
    s.until("it is open again", |s| s.server.task("Pay the rent").is_some());
}

impl Session {
    fn open_completed(&mut self) {
        self.press("id:nav-completed");
        self.until("Completed opens", |s| s.shows("id:completed-page"));
    }
}

#[test]
fn a_change_the_server_never_got_is_rolled_back() {
    let mut s = Session::start();
    let task = "Buy coffee beans";
    s.server.set_offline(true);
    s.menu(task, &["Schedule", "Tomorrow"]);
    s.until("the failure shows", |s| s.shows("id:error-banner"));
    s.sees(task);
    assert_eq!(s.due(task), today_ymd());
    s.server.set_offline(false);
    s.key("cmd+r");
    s.gone("id:error-banner");
}

#[test]
fn starts_from_the_cache_without_a_network() {
    let mut s = Session::start();
    s.app.wait(Duration::from_millis(400)).unwrap();
    s.server.set_offline(true);
    s.app = launch(&s.config);
    s.sees("Write release notes");
    s.until("it says so", |s| s.text_of("id:sync-status").starts_with("Offline"));
    s.sees("id:error-banner");
    s.server.set_offline(false);
    s.key("cmd+r");
    s.gone("id:sync-status");
    s.gone("id:error-banner");
}

#[test]
fn the_dialogs_open_and_close() {
    let mut s = Session::start();
    for (open, dialog) in [("id:shortcuts-btn", "id:shortcuts-modal"), ("id:about-btn", "id:about-modal")] {
        s.press("id:help-btn");
        s.press(open);
        s.sees(dialog);
        s.key("escape");
        s.gone(dialog);
    }
    for (open, dialog) in [
        ("id:create-project-btn", "id:create-project-modal"),
        ("id:cmd-palette-btn", "id:command-palette"),
        ("id:add-task-btn", "id:quick-add-modal"),
        ("id:view-options-btn", "id:view-options-popover"),
    ] {
        s.press(open);
        s.until(dialog, |s| s.shows(dialog));
        s.key("escape");
        s.gone(dialog);
    }
    s.press("id:sidebar-collapse");
    s.gone("id:sidebar");
    s.press("id:sidebar-expand");
    s.sees("My Projects");
}

#[test]
fn moves_labels_and_prioritizes_from_the_keyboard() {
    let mut s = Session::start();
    s.open("nav-inbox", "Inbox");
    s.key("j");
    s.key("v");
    s.sees("id:picker");
    s.type_in("id:picker-input", "review");
    s.app.submit("id:picker-input").unwrap();
    s.until("it moved to a section", |s| s.field("Renew the domain", "section_id") == "review");
    s.gone("id:picker");

    s.key("j");
    s.key("l");
    s.press("id:pick-@focus");
    s.until("it has the label", |s| {
        s.field("Book the dentist", "labels").as_array().is_some_and(|l| l.contains(&"focus".into()))
    });
    s.key("escape");
    s.gone("id:picker");
    s.key("y");
    s.press("id:pick-Priority 2");
    s.until("it has the priority", |s| s.field("Book the dentist", "priority") == 3);
    s.key("shift+t");
    s.until("it has no date", |s| s.field("Book the dentist", "due").is_null());
}

#[test]
fn goes_back_and_forward_through_the_views() {
    let mut s = Session::start();
    s.key("g");
    s.key("v");
    s.until("filters open", |s| s.title() == "Filters & Labels");
    s.open("project-studio", "Studio");
    s.key("cmd+[");
    s.key("cmd+[");
    s.until("back on Today", |s| s.title() == "Today");
    s.key("cmd+]");
    s.until("forward", |s| s.title() == "Filters & Labels");
    s.key("h");
    s.until("home", |s| s.title() == "Today");
}

#[test]
fn shift_ends_a_repeating_task_for_good() {
    let mut s = Session::start();
    let id = s.id("Water the plants");
    s.app.hold_keys("shift", true).unwrap();
    s.press(&format!("id:check-{id}"));
    s.app.hold_keys("shift", false).unwrap();
    s.until("it is archived", |s| s.server.is_completed("Water the plants"));
}

#[test]
fn repeating_after_completion_is_sent_as_typed() {
    let mut s = Session::start();
    s.key("q");
    s.type_in("id:quick-add-title", "Change the filter every! 2 months");
    s.press("id:quick-add-submit");
    s.until("it is saved", |s| s.server.task("Change the filter").is_some());
    assert_eq!(s.field("Change the filter", "due")["string"], "every! 2 months");
}

#[test]
fn a_recognized_date_can_stay_in_the_name() {
    let mut s = Session::start();
    s.key("q");
    s.type_in("id:quick-add-title", "Watch Friday tomorrow");
    s.press("id:quick-add-plain");
    s.press("id:quick-add-submit");
    s.until("the name is whole", |s| s.server.task("Watch Friday tomorrow").is_some());
}

#[test]
fn sections_fold_and_completed_tasks_show() {
    let mut s = Session::start();
    s.open("project-studio", "Studio");
    s.press("id:fold-sec-doing");
    s.gone("Write release notes");
    s.key("cmd+alt+0");
    s.sees("Write release notes");
    s.key("shift+v");
    s.sees("id:column-sec-doing");
    s.press("id:fold-sec-doing");
    s.gone("Write release notes");
    s.press("id:fold-sec-doing");
    s.sees("Write release notes");
    s.layout("list");
    let id = s.id("Send the invoice to Rara");
    s.press(&format!("id:check-{id}"));
    s.until("it is done", |s| s.server.is_completed("Send the invoice to Rara"));
    s.press("id:view-options-btn");
    s.press("id:show-completed");
    s.until("it shows among the completed", |s| s.shows(&format!("id:reopen-{id}")));
}

#[test]
fn a_task_is_added_at_the_top() {
    let mut s = Session::start();
    s.open("project-studio", "Studio");
    s.key("shift+a");
    s.type_in("id:quick-add-title", "First of all");
    s.app.submit("id:quick-add-title").unwrap();
    let both = ["First of all", "Send the invoice to Rara"];
    s.until("it is first", |s| s.order(&both) == both);
}

#[test]
fn a_column_has_its_own_add_task() {
    let mut s = Session::start();
    s.open("project-studio", "Studio");
    s.layout("board");
    s.press("id:add-to-sec-doing");
    s.sees("id:inline-add-card");
    s.sees("Studio / Doing");
    for name in ["Draft the changelog", "Ask for a review"] {
        s.type_in("id:quick-add-title", name);
        s.press("id:quick-add-submit");
        s.until("it is in the column", |s| s.field(name, "section_id") == "doing");
        s.until("the editor is ready for the next", |s| s.input("id:quick-add-title").is_empty());
    }
    s.press("id:quick-add-cancel");
    s.gone("id:inline-add-card");

    // Today is where a task added on Today goes, until the date is taken off.
    s.open("nav-today", "Today");
    s.press("id:inline-add-trigger");
    s.press("id:quick-add-date-clear");
    s.type_in("id:quick-add-title", "Some day");
    s.press("id:quick-add-project");
    s.press("role:menuitemcheckbox[Home]");
    s.press("id:quick-add-submit");
    s.until("it is saved", |s| s.field("Some day", "project_id") == "home");
    assert!(s.field("Some day", "due").is_null());
}

#[test]
fn subtasks_are_counted_and_live_in_their_card() {
    let mut s = Session::start();
    s.open("project-studio", "Studio");
    s.layout("board");
    let parent = s.id("Write release notes");
    let count = format!("id:subtasks-{parent}");
    s.until("one of three is done", |s| s.text_of(&count) == "1/3");
    s.press(&count);
    s.gone("List the changes");
    s.press(&count);
    s.press(&format!("id:check-{}", s.id("List the changes")));
    s.until("two are done", |s| s.text_of(&count) == "2/3");
    s.press("id:undo-btn");
    s.until("one again", |s| s.text_of(&count) == "1/3");
    s.sees("List the changes");

    // The details show the completed one as well, and open it again.
    s.open_task("Write release notes");
    s.sees("Agree on the outline");
    s.press("id:inspector-hide-done");
    s.gone("Agree on the outline");
    s.press("id:inspector-hide-done");
    let done = s.server.all("completed");
    let done = done.iter().find(|t| t["content"] == "Agree on the outline").unwrap()["id"].clone();
    s.press(&format!("id:subtask-reopen-{}", done.as_str().unwrap()));
    s.until("it is open", |s| s.server.task("Agree on the outline").is_some());
    s.until("none are done", |s| s.text_of("id:inspector-subtask-count") == "0/3");

    // A sub-task opens in the same place, and leads back.
    s.press(&format!("id:subtask-{}", s.id("Take screenshots")));
    s.until("the sub-task opens", |s| s.input("id:inspector-title") == "Take screenshots");
    s.press("id:inspector-parent");
    s.until("back at the task", |s| s.input("id:inspector-title") == "Write release notes");
}

#[test]
fn completed_subtasks_are_counted_when_a_sync_does_not() {
    let server = DemoServer::start();
    server.hide_completed_counts();
    let mut s = Session::start_on(server, |_| {});
    let count = format!("id:subtasks-{}", s.id("Write release notes"));
    s.until("one of three is done", |s| s.text_of(&count) == "1/3");
    s.open_task("Write release notes");
    s.sees("Agree on the outline");
}

#[test]
fn the_open_task_is_what_the_keys_are_for() {
    let mut s = Session::start();
    s.open_task("Buy coffee beans");
    s.key("j");
    s.until("the next task", |s| s.input("id:inspector-title") == "Water the plants");
    s.key("k");
    s.key("1");
    s.until("P1", |s| s.field("Buy coffee beans", "priority") == 4);
    // What is about the list behind it waits.
    for key in ["a", "h", "s", "cmd+1"] {
        s.key(key);
    }
    s.app.wait(Duration::from_millis(150)).unwrap();
    assert!(!s.shows("id:inline-add-card"));
    assert!(s.shows("id:inspector-pane"));
    s.key("e");
    s.until("it is done", |s| s.server.is_completed("Buy coffee beans"));
    s.gone("id:inspector-pane");
}

#[test]
fn sections_are_added_to_the_inbox() {
    let mut s = Session::start();
    s.open("nav-inbox", "Inbox");
    s.press("id:add-section-btn");
    s.type_in("id:new-section-name", "Errands");
    s.press("id:new-section-save");
    s.until("it is saved", |s| s.server.all("sections").iter().any(|x| x["name"] == "Errands"));
    s.gone("id:new-section-name");
    s.sees("Errands");
    let sections = s.server.all("sections");
    assert_eq!(sections.iter().find(|x| x["name"] == "Errands").unwrap()["project_id"], "inbox");
}

#[test]
fn a_new_section_is_opened_in_sight_and_goes_last() {
    let mut s = Session::start();
    s.app.set_viewport(size(px(1000.0), px(520.0))).unwrap();
    for (nav, title) in [("nav-inbox", "Inbox"), ("project-studio", "Studio")] {
        for layout in ["list", "board"] {
            s.open(nav, title);
            s.press("id:view-options-btn");
            s.press(&format!("id:layout-{layout}"));
            s.press("id:view-options-btn");
            s.press("id:view-menu-btn");
            s.press("role:menuitem[Add section]");
            s.until(&format!("the {layout} of {title} scrolls to the field"), |s| {
                let field = s.app.screen().layout("id:new-section-name").ok().flatten();
                field.is_some_and(|field| !field.clipped)
            });
            let name = format!("Last {layout}");
            s.type_in("id:new-section-name", &name);
            s.app.submit("id:new-section-name").unwrap();
            s.gone("id:new-section-name");
            s.sees(&name);
        }
        let texts = s.app.screen().texts();
        let at = |name: &str| texts.iter().position(|t| *t == name).expect(name);
        assert!(at("Last list") < at("Last board"));
    }
}

#[test]
fn the_menu_of_a_view_edits_its_project() {
    let mut s = Session::start();
    s.open("project-studio", "Studio");
    s.press("id:view-menu-btn");
    s.press("role:menuitem[Add section]");
    s.sees("id:new-section-name");
    s.press("id:view-menu-btn");
    s.press("role:menuitem[Edit project…]");
    s.sees("id:create-project-modal");
    s.key("escape");
    s.gone("id:create-project-modal");
    s.press("id:nav-back");
    s.until("back on Today", |s| s.title() == "Today");
    assert_eq!(s.text_of("id:view-count"), "5 tasks");
}

#[test]
fn a_narrow_window_covers_the_list_with_the_sidebar() {
    let mut s = Session::start();
    assert!(s.shows("id:sidebar"));
    s.app.set_viewport(size(px(480.0), px(520.0))).unwrap();
    s.gone("id:sidebar");
    let fits = |s: &Session, selector: &str| {
        let bounds = s.app.screen().layout(selector).unwrap().expect(selector).bounds;
        assert!(
            bounds.origin.x.0 >= 0.0 && bounds.origin.x.0 + bounds.size.width.0 <= 480.0,
            "{selector} is cut off: {bounds:?}"
        );
    };

    s.press("id:sidebar-expand");
    s.sees("id:sidebar-over");
    s.press("id:project-studio");
    s.until("Studio opens", |s| s.title() == "Studio");
    s.gone("id:sidebar");
    s.key("m");
    s.sees("id:sidebar-over");
    s.key("escape");
    s.gone("id:sidebar-over");

    s.open_task("Write release notes");
    fits(&s, "id:inspector-pane");
    fits(&s, "id:inspector-title");
    s.sees("Deadline");
    s.key("escape");
    s.gone("id:inspector-pane");
    s.key("q");
    s.sees("id:quick-add-modal");
    fits(&s, "id:quick-add-modal");
    s.key("escape");
    s.key("cmd+k");
    s.sees("id:command-palette");
    fits(&s, "id:command-palette");
    s.key("escape");
    s.key("cmd+,");
    s.sees("id:settings");
    fits(&s, "id:settings");
    s.press("id:settings-theme");
    s.sees("Your themes");
    fits(&s, "id:accent-kale");
    s.key("escape");
    s.press("id:view-options-btn");
    s.sees("id:view-options-popover");
    fits(&s, "id:view-options-popover");
    s.press("id:view-options-btn");

    s.app.set_viewport(size(px(1280.0), px(800.0))).unwrap();
    s.sees("id:sidebar");
    assert!(!s.shows("id:sidebar-over"));
}

#[test]
fn settings_are_found_by_what_they_are_about() {
    let mut s = Session::start();
    s.key("cmd+,");
    s.type_in("id:settings-search", "dock");
    s.gone("id:settings-theme");
    s.press("id:settings-general");
    s.until("General opens", |s| s.text_of("id:settings-title") == "General");
    s.press("id:home-inbox");
    s.app.clear("id:settings-search").unwrap();
    s.press("id:settings-sidebar");
    s.press("id:show-reporting");
    s.gone("id:nav-completed");

    // Both are kept, also after logging out.
    s.app.on_dialog(|_| DialogAnswer::Press("Log out".into()));
    s.press("id:settings-account");
    s.press("id:settings-log-out");
    s.sees("id:auth-token-input");
    s.config.tokens.save("demo-token").unwrap();
    s.app = launch(&s.config);
    s.until("Inbox is the home view", |s| s.shows("id:view-title") && s.title() == "Inbox");
    assert!(!s.shows("id:nav-completed"));
}

#[test]
fn the_theme_follows_the_account_only_when_asked() {
    let mut s = Session::start();
    s.key("cmd+,");
    s.press("id:settings-theme");
    s.press("id:accent-kale");
    s.press("id:theme-dark");
    s.app.wait(Duration::from_millis(200)).unwrap();
    let theme = |s: &Session| {
        let (id, appearance, ..) = s.server.settings();
        (id, appearance)
    };
    assert_eq!(theme(&s), ("0".to_owned(), "system".to_owned()), "not synced yet");

    s.press("id:sync-theme");
    s.press("id:accent-blueberry");
    s.until("the account has it", |s| theme(s).0 == "6");
    s.press("id:theme-light");
    s.until("and the appearance", |s| theme(s).1 == "light");

    let chosen = |s: &Session, name: &str| {
        let inside = |selector: &str| s.app.screen().layout(selector).unwrap().map(|l| l.bounds);
        let (Some(card), Some(mark)) = (inside(&format!("id:accent-{name}")), inside("id:accent-chosen")) else {
            return false;
        };
        mark.origin.x.0 > card.origin.x.0
            && mark.origin.x.0 < card.origin.x.0 + card.size.width.0
            && mark.origin.y.0 > card.origin.y.0
            && mark.origin.y.0 < card.origin.y.0 + card.size.height.0
    };
    s.until("Blueberry is marked", |s| chosen(s, "blueberry"));
    s.server.change_theme("12", "dark");
    s.key("escape");
    s.key("cmd+r");
    s.key("cmd+,");
    s.press("id:settings-theme");
    s.until("changed on another device", |s| chosen(s, "raspberry"));
}

#[test]
fn notification_settings_are_those_of_the_account() {
    let mut s = Session::start();
    s.key("cmd+,");
    s.press("id:settings-notifications");
    let email = |s: &Session| s.server.settings().3["note_added"]["notify_email"].clone();
    s.until("they are read", |s| s.server.log().iter().filter(|l| l.contains("sync")).count() > 1);
    s.app.wait(Duration::from_millis(200)).unwrap();
    s.press("id:notice-note_added-email");
    s.until("off", |s| email(s) == false);
    s.press("id:notice-note_added-email");
    s.until("on again", |s| email(s) == true);

    s.press("id:settings-reminders");
    s.app.wait(Duration::from_millis(200)).unwrap();
    s.press("id:todoist-email");
    s.until("reminders by email", |s| s.server.settings().2["reminder_email"] == true);

    s.server.set_offline(true);
    s.press("id:todoist-mobile");
    s.sees("id:settings-error");
    assert_eq!(s.server.settings().2["reminder_push"], true);
}

#[test]
fn settings_the_server_does_not_tell_are_not_guessed() {
    let mut s = Session::start();
    s.server.hide_settings();
    s.key("cmd+,");
    s.press("id:settings-notifications");
    s.app.wait(Duration::from_millis(300)).unwrap();
    s.press("id:notice-note_added-email");
    s.app.wait(Duration::from_millis(200)).unwrap();
    assert!(!s.server.log().iter().any(|l| l.contains("notification_setting")), "{:?}", s.server.log());
}

#[test]
fn performance_shows_what_the_app_uses() {
    let mut s = Session::start();
    s.key("cmd+alt+p");
    s.sees("id:performance");
    for name in ["CPU", "Memory", "Threads", "Requests to Todoist", "Running for"] {
        s.sees(name);
    }
    s.until("memory is measured", |s| s.text_of("id:performance-memory").ends_with("MB"));
    s.press("id:performance-copy");
    s.sees("Copied");
    s.key("escape");
    s.gone("id:performance");
}
