// A walk through the app on the real platform, with pictures of each screen in `screenshots/`:
//
//   nsh test --target macos --headless
//
// The behavior itself is covered by `cargo test` (tests/e2e.rs). This only checks that the same
// app starts and draws inside a real window, against the built-in demo data.
import { expect, open, test } from "nsh/test";

type App = Awaited<ReturnType<typeof open>>;

async function start(): Promise<App> {
  const app = await open(".");
  await app.setViewport(1240, 800);
  await app.waitFor("Write release notes");
  // Only the demo has this task: stop before touching anything if this is a real account.
  expect(app.shows("Send the invoice to Rara")).toBe(true);
  return app;
}

async function picture(app: App, name: string) {
  try {
    await app.screenshot(`screenshots/${name}.png`);
  } catch {
    // Without `--target` there are no pixels to take a picture of.
  }
}

async function layout(app: App, name: string) {
  await app.press("id:view-options-btn");
  await app.press(`id:layout-${name}`);
  await app.press("id:view-options-btn");
}

for (const theme of ["light", "dark"]) {
  test(`draws every screen, ${theme}`, async () => {
    const app = await start();
    await app.press("id:profile-btn");
    await app.press("id:menu-settings");
    await picture(app, "settings-account");
    await app.press("id:settings-theme");
    await app.press(`id:theme-${theme}`);
    await picture(app, `settings-${theme}`);
    for (const page of ["general", "sidebar", "productivity", "reminders", "notifications"]) {
      await app.press(`id:settings-${page}`);
      await picture(app, `settings-${page}-${theme}`);
    }
    await app.press("id:settings-close");
    await picture(app, `today-${theme}`);
    await app.press("id:profile-btn");
    await app.waitFor("id:account-menu");
    await picture(app, `account-${theme}`);
    await app.keyboard.press("escape");

    await app.press("id:nav-upcoming");
    await app.waitFor("Book the dentist");
    await picture(app, `upcoming-${theme}`);
    await layout(app, "calendar");
    await picture(app, `calendar-${theme}`);

    await app.press("id:project-studio");
    await app.waitFor("Plan the workshop");
    await picture(app, `project-${theme}`);
    await layout(app, "board");
    await app.waitFor("id:column-sec-doing");
    await picture(app, `board-${theme}`);
    await app.press("id:add-to-sec-review");
    await app.waitFor("id:inline-add-card");
    await picture(app, `board-add-${theme}`);
    await app.press("id:quick-add-cancel");
    await app.press("id:view-options-btn");
    await app.waitFor("id:view-options-popover");
    await picture(app, `display-${theme}`);
    await app.keyboard.press("escape");

    await app.press("id:nav-filters");
    await app.waitFor("id:filters-page");
    await picture(app, `filters-${theme}`);
    await app.press("id:add-filter-btn");
    await app.type("id:editor-name", "Quiet work");
    await app.type("id:editor-query", "##Studio & (@focus | p1)");
    await picture(app, `filter-editor-${theme}`);
    await app.keyboard.press("escape");

    await app.press("id:nav-completed");
    await app.waitFor("Pay the rent");
    await picture(app, `completed-${theme}`);

    await app.press("id:nav-today");
    await app.press("id:inline-add-trigger");
    await app.waitFor("id:inline-add-card");
    await picture(app, `today-add-${theme}`);
    await app.press("id:quick-add-cancel");
    await app.press("Write release notes");
    await app.waitFor("id:inspector-pane");
    await picture(app, `details-${theme}`);
    await app.keyboard.press("escape");

    await app.press("id:add-task-btn");
    await app.type("id:quick-add-title", "Rapat tim besok jam 9 p1 @focus selama 30 menit #Stu");
    await picture(app, `quick-add-${theme}`);
    await app.press("id:quick-add-cancel");

    await app.press("id:cmd-palette-btn");
    await app.type("id:command-palette-input", "wo");
    await picture(app, `palette-${theme}`);
    await app.keyboard.press("escape");
    await app.press("id:help-btn");
    await app.press("id:shortcuts-btn");
    await app.waitFor("id:shortcuts-modal");
    await picture(app, `shortcuts-${theme}`);
    await app.keyboard.press("escape");
    await app.press("id:help-btn");
    await app.press("id:about-btn");
    await app.waitFor("id:about-modal");
    await picture(app, `about-${theme}`);
    await app.keyboard.press("escape");

    app.onDialog(() => "Log out");
    await app.press("id:profile-btn");
    await app.press("id:menu-log-out");
    await app.waitFor("id:auth-token-input");
    await picture(app, `sign-in-${theme}`);
  });
}

test("typing goes to the field that just opened", async () => {
  const app = await start();
  await app.press("id:inline-add-trigger");
  await app.waitFor("id:quick-add-title");
  for (const key of ["t", "e", "a"]) await app.keyboard.press(key);
  expect(app.value("id:quick-add-title")).toBe("tea");
  await app.press("id:quick-add-cancel");

  await app.keyboard.press("j");
  for (const [key, field] of [["t", "id:date-input"], ["v", "id:picker-input"], ["l", "id:picker-input"]]) {
    await app.keyboard.press(key);
    await app.waitFor(field);
    await app.keyboard.press("z");
    expect(app.value(field)).toBe("z");
    await app.keyboard.press("escape");
  }

  // The arrows move through the matches instead of the text.
  await app.press("id:cmd-palette-btn");
  await app.type("id:command-palette-input", "wo");
  await app.keyboard.press("down");
  await app.keyboard.press("enter");
  await app.waitFor("id:inspector-pane");
  expect(app.value("id:inspector-title")).toBe("Plan the workshop");
});

test("a section is added to the inbox by typing alone", async () => {
  const app = await start();
  await app.setViewport(1000, 520);
  await app.press("id:nav-inbox");
  await app.waitFor("id:add-section-btn");
  await app.keyboard.press("s");
  await app.waitFor("id:new-section-name");
  for (const key of ["t", "e", "a"]) await app.keyboard.press(key);
  expect(app.value("id:new-section-name")).toBe("tea");
  await picture(app, "new-section");
  await app.keyboard.press("enter");
  await app.waitFor("tea");
  expect(app.shows("id:new-section-name")).toBe(false);
});

test("fits a small window, in another color", async () => {
  const app = await start();
  await app.press("id:profile-btn");
  await app.press("id:menu-settings");
  await app.press("id:settings-theme");
  await app.press("id:accent-blueberry");
  await app.press("id:theme-dark");
  await app.setViewport(480, 640);
  await picture(app, "small-settings");
  await app.press("id:settings-close");
  await picture(app, "small-today");
  await app.press("id:sidebar-expand");
  await app.waitFor("id:sidebar-over");
  await picture(app, "small-sidebar");
  await app.press("id:nav-upcoming");
  await app.waitFor("Book the dentist");
  await picture(app, "small-upcoming");
  await layout(app, "calendar");
  await picture(app, "small-calendar");
  await app.press("id:sidebar-expand");
  await app.press("id:project-studio");
  await layout(app, "board");
  await picture(app, "small-board");
  await layout(app, "list");
  await app.press("Write release notes");
  await app.waitFor("id:inspector-pane");
  await picture(app, "small-details");
  await app.keyboard.press("escape");
  await app.press("id:sidebar-expand");
  await app.press("id:nav-completed");
  await app.waitFor("Pay the rent");
  await picture(app, "small-reporting");
  await app.press("id:add-task-btn").catch(() => {});
  await app.keyboard.press("escape");

  await app.setViewport(1000, 700);
  await app.press("id:profile-btn");
  await app.press("id:menu-performance");
  await app.waitFor("id:performance");
  await new Promise((done) => setTimeout(done, 6000));
  await picture(app, "performance");
});

test("the shortcuts of the menu bar work once", async () => {
  const app = await start();
  await app.keyboard.press("cmd+alt+s");
  await app.waitFor("id:sidebar-expand");
  await app.keyboard.press("cmd+alt+s");
  await app.waitFor("id:sidebar");
  await app.keyboard.press("cmd+3");
  await app.waitFor("Book the dentist");
  await app.keyboard.press("cmd+[");
  await app.waitFor("id:reschedule-overdue");
  await app.keyboard.press("cmd+alt+p");
  await app.waitFor("id:performance");
  await app.keyboard.press("escape");
  await app.keyboard.press("cmd+,");
  await app.waitFor("id:settings");
});
