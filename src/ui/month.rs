//! Months of days: the calendar layout and the small one in the date dialog.

use chrono::{Datelike, Duration, Months, NaiveDate};
use nsh_core::prelude::*;

use crate::api::priority_color_hex;
use crate::lists::{self, Place, Row, ViewOptions};
use crate::state::{AppState, today_ymd};
use crate::ui::kit::{self, body, icon_button, row, small};
use crate::ui::{icons, palette, task_menu};

/// The weeks that cover the month of `first`, from Monday.
fn weeks(first: NaiveDate) -> Vec<Vec<NaiveDate>> {
    let start = first - Duration::days(first.weekday().num_days_from_monday().into());
    let next_month = first + Months::new(1);
    (0..6)
        .map(|w| (0..7).map(|d| start + Duration::days(w * 7 + d)).collect::<Vec<_>>())
        .take_while(|week| week[0] < next_month)
        .collect()
}

fn ymd(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

fn header(state: AppState, prefix: &str) -> View {
    let step = move |forward: bool| {
        move || {
            state.calendar_month.update(|m| {
                *m = if forward { *m + Months::new(1) } else { *m - Months::new(1) };
            });
        }
    };
    row()
        .justify_between()
        .child(
            body(move || state.calendar_month.get().format("%B %Y").to_string())
                .font_weight(FontWeight::SEMIBOLD),
        )
        .child(
            row()
                .gap(px(2.0))
                .child(icon_button(
                    &format!("{prefix}-prev"),
                    "Previous month",
                    icons::chevron_left(14.0, palette::TEXT_SECONDARY),
                    step(false),
                ))
                .child(icon_button(
                    &format!("{prefix}-next"),
                    "Next month",
                    icons::chevron_right(14.0, palette::TEXT_SECONDARY),
                    step(true),
                )),
        )
}

fn weekday_names() -> impl IntoElement {
    row().children(["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].map(|name| {
        view().flex_1().items_center().py_1().child(small(name))
    }))
}

/// A small month to pick a day from.
pub fn picker(state: AppState, on_pick: impl Fn(String) + Clone + 'static) -> impl IntoElement {
    let today = today_ymd();
    view()
        .gap_1()
        .child(header(state, "pick"))
        .child(weekday_names())
        .child(each(
            move || weeks(state.calendar_month.get()),
            |week| week[0],
            move |week, _| {
                let on_pick = on_pick.clone();
                let today = today.clone();
                row().children(week.get_untracked().into_iter().map(move |date| {
                    let (day, on_pick) = (ymd(date), on_pick.clone());
                    let is_today = day == today;
                    let outside = move || date.month() != state.calendar_month.get().month();
                    view()
                        .test_id(&format!("pick-{day}"))
                        .flex_1()
                        .h(px(28.0))
                        .rounded(px(6.0))
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(palette::SIDEBAR_HOVER))
                        .on_press(move || on_pick(day.clone()))
                        .child(body(date.day().to_string()).text_color(move || {
                            if is_today {
                                palette::brand()
                            } else if outside() {
                                palette::TEXT_MUTED
                            } else {
                                palette::TEXT
                            }
                        }))
                }))
            },
        ))
}

/// The open view as a month, with its tasks on their days.
pub fn calendar_view(state: AppState) -> impl IntoElement {
    // Day by day whatever the grouping, and past days too.
    let rows = computed(move || {
        let (view, search) = (state.active_view.get(), state.search_query.get());
        let options = ViewOptions { group_by: lists::GroupBy::None, ..state.options() };
        state.with_data(|data| {
            let mut unfolded = lists::groups(data, &view, &options, &search, data.today);
            unfolded.drain(..).flat_map(|g| g.rows).collect::<Vec<Row>>()
        })
    });
    let undated = computed(move || rows.get().iter().filter(|r| r.task.due.is_none()).count());
    view()
        .test_id("calendar-view")
        .flex_1()
        .px_6()
        .pb_4()
        .gap_1()
        .child(header(state, "calendar"))
        .child(weekday_names())
        .child(
            scroll().flex_1().child(view().gap_1().child(each(
                move || weeks(state.calendar_month.get()),
                |week| week[0],
                move |week, _| {
                    row()
                        .items_stretch()
                        .gap_1()
                        .children(week.get_untracked().into_iter().map(move |date| day_cell(state, rows, date)))
                },
            ))),
        )
        .child(when(move || undated.get() > 0, move || {
            small(move || match undated.get() {
                1 => "1 task has no date".to_owned(),
                n => format!("{n} tasks have no date"),
            })
        }))
}

fn day_cell(state: AppState, rows: Memo<Vec<Row>>, date: NaiveDate) -> impl IntoElement {
    let day = ymd(date);
    let is_today = day == today_ymd();
    let place = Place::Day(day.clone());
    let (here, add) = (day.clone(), place.clone());
    let cell = view()
        .test_id(&format!("cell-{day}"))
        .flex_1()
        .min_h(px(92.0))
        .p_1()
        .gap(px(2.0))
        .rounded(px(7.0))
        .border_1()
        .bg(move || {
            if date.month() == state.calendar_month.get().month() {
                palette::SIDEBAR_BG
            } else {
                AdaptiveColor::TRANSPARENT
            }
        })
        .on_press(move || state.open_quick_add_at(&add))
        .child(
            small(date.day().to_string())
                .font_weight(if is_today { FontWeight::BOLD } else { FontWeight::NORMAL })
                .text_color(if is_today { palette::accent_ink() } else { palette::TEXT_SECONDARY }),
        )
        .child(each(
            move || {
                let mut tasks: Vec<_> = rows.get().into_iter().map(|r| r.task).collect();
                tasks.retain(|t| t.due_date_ymd() == Some(&here));
                tasks
            },
            |t| t.id.clone(),
            move |task, _| {
                let snapshot = task.get_untracked();
                let (id, menu_id) = (snapshot.id.clone(), snapshot.id.clone());
                let el = row()
                    .test_id(&format!("event-{id}"))
                    .px_1()
                    .py(px(2.0))
                    .gap_1()
                    .rounded(px(4.0))
                    .overflow_hidden()
                    .bg(palette::SURFACE)
                    .cursor_pointer()
                    .drag_value(DragValue::new(kit::DraggedTask(id)))
                    .drag_preview(super::drag_chip(&snapshot.content))
                    .on_press(move || state.open_inspector(task.get_untracked()))
                    .child(view().size(px(6.0)).flex_shrink_0().rounded_full().bg(move || {
                        let (light, dark) = priority_color_hex(task.get().priority);
                        AdaptiveColor::rgb(light, dark)
                    }))
                    .child(
                        text(move || crate::markdown::plain(&task.get().content))
                            .flex_1()
                            .min_w(px(0.0))
                            .text_size(px(11.0))
                            .number_of_lines(1)
                            .truncate()
                            .text_color(palette::TEXT),
                    );
                kit::with_menu(el, move || task_menu::items(state, &menu_id))
            },
        ));
    kit::drop_target(state, format!("cell-{day}"), cell, move |ids, _| {
        state.drop_on_place(&ids, &place);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_month_is_whole_weeks_from_monday() {
        let weeks = weeks(NaiveDate::from_ymd_opt(2027, 2, 1).unwrap());
        assert_eq!(weeks.len(), 4);
        assert_eq!(ymd(weeks[0][0]), "2027-02-01");
        let weeks = super::weeks(NaiveDate::from_ymd_opt(2026, 8, 1).unwrap());
        assert_eq!(weeks.len(), 6);
        assert_eq!(ymd(weeks[5][6]), "2026-09-06");
    }
}
