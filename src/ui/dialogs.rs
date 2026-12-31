//! The date dialog, and the dialogs that edit a filter or a label.

use nsh_core::prelude::*;

use crate::api::CreateLabelRequest;
use crate::dates;
use crate::lists;
use crate::state::{ActiveView, AppState, DateTarget, Editor, friendly_date_heading, today_ymd};
use crate::ui::kit::{self, body, row, small};
use crate::ui::task_menu::quick_dates;
use crate::ui::{month, palette};

const DURATIONS: [(&str, Option<u32>); 6] = [
    ("None", None),
    ("15m", Some(15)),
    ("30m", Some(30)),
    ("45m", Some(45)),
    ("1h", Some(60)),
    ("2h", Some(120)),
];

pub fn date_dialog(state: AppState) -> impl IntoElement {
    let read = computed(move || {
        dates::parse_due(state.date_text.get().trim(), chrono::Local::now().date_naive())
    });
    // A picked day keeps the time and the repetition; a typed phrase replaces both.
    let pick_day = move |day: String| match state.date_target.get_untracked() {
        Some(DateTarget::Tasks(ids)) => {
            state.date_target.set(None);
            state.move_to_day(&ids, &day);
        }
        Some(DateTarget::QuickAdd) => {
            state.date_target.set(None);
            state.quick_add_due.set(day);
        }
        None => {}
    };
    let set_phrase = move |phrase: Option<String>| match state.date_target.get_untracked() {
        Some(DateTarget::Tasks(ids)) => {
            state.date_target.set(None);
            state.set_due(&ids, phrase.as_deref());
        }
        Some(DateTarget::QuickAdd) => {
            state.date_target.set(None);
            state.quick_add_due.set(phrase.unwrap_or_default());
        }
        None => {}
    };
    let submit = move || {
        if let Some(due) = read.get_untracked() {
            set_phrase(Some(due.phrase));
        }
    };
    let durations = move || {
        let Some(DateTarget::Tasks(ids)) = state.date_target.get_untracked() else {
            return view();
        };
        view().gap_1().child(small("Takes")).child(row().gap_1().children(DURATIONS.map(
            |(label, minutes)| {
                let (shown, ids) = (ids.clone(), ids.clone());
                kit::chip(
                    &format!("duration-{label}"),
                    label,
                    move || {
                        let tasks = state.tasks.get();
                        let first = tasks.iter().find(|t| Some(&t.id) == shown.first());
                        first.and_then(|t| t.duration_minutes()) == minutes
                    },
                    move || state.set_duration(&ids, minutes),
                )
            },
        )))
    };
    kit::dialog(
        "date-dialog",
        320.0,
        move || state.date_target.set(None),
        view()
            .p_3()
            .gap_3()
            .child(kit::text_field("date-input", state.date_text, "Type a date, like “every mon 9am”", submit))
            .child(when(move || !state.date_text.get().trim().is_empty(), move || {
                small(move || match read.get() {
                    Some(due) => {
                        let mut line = friendly_date_heading(&due.date.format("%Y-%m-%d").to_string(), &today_ymd());
                        if let Some(time) = due.time {
                            line += &format!(" · {}", time.format("%H:%M"));
                        }
                        if due.recurrence.is_some() {
                            line += &format!(" · {}", due.phrase);
                        }
                        line
                    }
                    None => "Not a date yet".to_owned(),
                })
                .test_id("date-preview")
            }))
            .child(
                row()
                    .flex_wrap()
                    .gap_1()
                    .children(quick_dates().into_iter().map(move |(label, day)| {
                        let id = format!("date-{}", label.to_lowercase().replace(' ', "-"));
                        kit::chip(&id, label, || false, move || pick_day(day.clone()))
                    }))
                    .child(kit::chip("date-none", "No date", || false, move || set_phrase(None))),
            )
            .child(month::picker(state, pick_day))
            .child(durations()),
    )
}

pub fn editor_dialog(state: AppState) -> impl IntoElement {
    let Some(editor) = state.editor.get_untracked() else {
        return view().into_element();
    };
    let close = move || state.editor.set(None);
    let (title, save): (&'static str, std::rc::Rc<dyn Fn()>) = match editor.clone() {
        Editor::Filter(filter) => (
            if filter.id.is_empty() { "Add filter" } else { "Edit filter" },
            std::rc::Rc::new(move || {
                let mut filter = filter.clone();
                filter.name = state.editor_name.get_untracked().trim().to_owned();
                filter.query = state.editor_query.get_untracked().trim().to_owned();
                filter.color = Some(state.editor_color.get_untracked());
                let today = chrono::Local::now().date_naive();
                if !filter.name.is_empty() && crate::filter::parse_lists(&filter.query, today).is_ok() {
                    state.save_filter(filter);
                }
            }),
        ),
        Editor::Label { id, old_name } => (
            if old_name.is_empty() { "Add label" } else { "Edit label" },
            std::rc::Rc::new(move || {
                let name = state.editor_name.get_untracked();
                let name = name.trim().trim_start_matches('@').to_owned();
                if !name.is_empty() {
                    let request = CreateLabelRequest {
                        name,
                        color: Some(state.editor_color.get_untracked()),
                        is_favorite: None,
                    };
                    state.save_label(id.clone(), old_name.clone(), request);
                }
            }),
        ),
    };
    let is_filter = matches!(editor, Editor::Filter(_));
    let (on_enter, on_enter_query, on_save) = (save.clone(), save.clone(), save);
    // How many tasks match, or what is wrong with the query.
    let verdict = computed(move || {
        let view = ActiveView::Query(state.editor_query.get());
        state.with_data(|data| match lists::query_error(data, &view) {
            Some(error) => (false, error),
            None => match lists::count(data, &view) {
                1 => (true, "Matches 1 task".to_owned()),
                n => (true, format!("Matches {n} tasks")),
            },
        })
    });
    let mut content = view()
        .p_4()
        .gap_3()
        .child(body(title).text_size(px(15.0)).font_weight(FontWeight::SEMIBOLD))
        .child(kit::text_field("editor-name", state.editor_name, "Name", move || on_enter()));
    if is_filter {
        content = content
            .child(kit::field(
                "editor-query",
                state.editor_query,
                "(today | overdue) & #Work",
                false,
                move || on_enter_query(),
            ))
            .child(
                small(move || verdict.get().1)
                    .test_id("editor-verdict")
                    .text_color(move || {
                        if verdict.get().0 { palette::TEXT_SECONDARY } else { palette::DATE_OVERDUE }
                    }),
            )
            .child(small(
                "Combine with & (and), | (or), ! (not) and ( ). Try: today, overdue, 7 days, no date, p1, @label, #Project, ##Project, /Section, search: word, due before: friday. A comma starts another list.",
            ));
    }
    kit::dialog(
        "editor-dialog",
        440.0,
        close,
        content
            .child(kit::color_choices(state.editor_color))
            .child(
                row()
                    .justify_end()
                    .gap_2()
                    .child(kit::button("editor-cancel", "Cancel", close))
                    .child(kit::primary_button("editor-save", "Save", move || on_save())),
            ),
    )
    .into_element()
}
