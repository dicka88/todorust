//! The list that opens on V, L and Y: where to move tasks, which labels or priority to give.

use nsh_core::prelude::*;

use crate::lists::{self, Place};
use crate::state::{AppState, Picker};
use crate::ui::kit::{self, body, row, small};
use crate::ui::{icons, palette};

#[derive(Clone, PartialEq)]
struct Entry {
    label: String,
    chosen: bool,
    act: Act,
}

#[derive(Clone, PartialEq)]
enum Act {
    Move(Place),
    Label(String),
    Priority(u8),
}

fn entries(state: AppState, picker: &Picker) -> Vec<Entry> {
    let tasks = state.tasks.get();
    let of = |ids: &[String]| -> Vec<_> {
        tasks.iter().filter(|t| ids.contains(&t.id)).cloned().collect()
    };
    match picker {
        Picker::Move(ids) => {
            let tasks = of(ids);
            let sections = state.sections.get();
            let mut out = Vec::new();
            for project in state.projects.get() {
                let own = sections.iter().filter(|s| s.project_id == project.id);
                let places = std::iter::once((project.name.clone(), None)).chain(
                    own.map(|s| (format!("{} / {}", project.name, s.name), Some(s.id.clone()))),
                );
                for (label, section_id) in places {
                    out.push(Entry {
                        label,
                        chosen: tasks
                            .iter()
                            .all(|t| t.project_id == project.id && t.section_id == section_id),
                        act: Act::Move(Place::Section { project_id: project.id.clone(), section_id }),
                    });
                }
            }
            out
        }
        Picker::Label(ids) => {
            let on = of(ids);
            lists::label_names(&state.labels.get(), &tasks)
                .into_iter()
                .map(|name| Entry {
                    chosen: on.iter().all(|t| t.labels.contains(&name)),
                    label: format!("@{name}"),
                    act: Act::Label(name),
                })
                .collect()
        }
        Picker::Priority(ids) => {
            let on = of(ids);
            (1..=4)
                .rev()
                .map(|p| Entry {
                    label: lists::priority_name(p).to_owned(),
                    chosen: on.iter().all(|t| t.priority == p),
                    act: Act::Priority(p),
                })
                .collect()
        }
    }
}

pub fn picker(state: AppState) -> impl IntoElement {
    let Some(picker) = state.picker.get_untracked() else {
        return view().into_element();
    };
    let (title, ids) = match &picker {
        Picker::Move(ids) => ("Move to…", ids.clone()),
        Picker::Label(ids) => ("Labels", ids.clone()),
        Picker::Priority(ids) => ("Priority", ids.clone()),
    };
    let typed = signal(String::new());
    let found = computed(move || {
        let typed = typed.get().trim().trim_start_matches(['#', '@']).to_lowercase();
        let mut entries = entries(state, &picker);
        entries.retain(|e| e.label.to_lowercase().contains(&typed));
        entries.truncate(60);
        entries
    });
    let at = kit::chosen_row(typed, move || found.with_untracked(Vec::len));
    let pick = std::rc::Rc::new(move |entry: &Entry| {
        match &entry.act {
            Act::Move(place) => state.drop_on_place(&ids, place),
            // Labels stay open: a task may get several.
            Act::Label(name) => return state.toggle_label(&ids, name),
            Act::Priority(p) => state.set_priority(&ids, *p),
        }
        state.picker.set(None);
    });
    let first = pick.clone();
    kit::dialog(
        "picker",
        340.0,
        move || state.picker.set(None),
        view()
            .gap_2()
            .child(small(title))
            .child(kit::text_field("picker-input", typed, "Type to search", move || {
                if let Some(entry) = found.get_untracked().get(at.get_untracked()) {
                    first(entry);
                }
            }))
            .child(scroll().max_h(px(320.0)).child(view().child(each(
                move || found.get(),
                |e| e.label.clone(),
                move |entry, index| {
                    let is_chosen = computed(move || index.get() == at.get());
                    let line = element_ref();
                    kit::follow(&line, is_chosen);
                    let pick = pick.clone();
                    let label = entry.get_untracked().label;
                    row()
                        .test_id(&format!("pick-{label}"))
                        .h(px(30.0))
                        .px_2()
                        .gap_2()
                        .rounded(px(6.0))
                        .cursor_pointer()
                        .element_ref(&line)
                        .bg(move || if is_chosen.get() { palette::ROW_HOVER } else { AdaptiveColor::TRANSPARENT })
                        .hover(|s| s.bg(palette::SIDEBAR_HOVER))
                        .on_press(move || pick(&entry.get_untracked()))
                        .child(body(label).flex_1())
                        .child(when(move || entry.get().chosen, || icons::check(13.0, palette::brand())))
                },
            )))),
    )
    .into_element()
}
