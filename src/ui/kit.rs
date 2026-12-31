//! Small pieces the screens are made of.

use nsh_base::{ContextMenuEvents, context_menu, input, menu, menu_item, menu_separator, submenu};
use nsh_core::element::StyleRefinement;
use nsh_core::element::{LinkedSignal, linked_signal};
use nsh_core::prelude::*;

use crate::state::AppState;
use crate::ui::{icons, palette};

/// Color names the API knows, for projects, labels and filters.
pub const COLORS: &[&str] = &[
    "red", "orange", "yellow", "green", "teal", "blue", "grape", "magenta", "charcoal",
];

pub fn body(content: impl IntoReactive<SharedString>) -> Text {
    text(content).text_size(px(13.0)).text_color(palette::TEXT)
}

pub fn small(content: impl IntoReactive<SharedString>) -> Text {
    text(content).text_size(px(11.5)).text_color(palette::TEXT_MUTED)
}

pub fn heading(content: impl IntoReactive<SharedString>) -> Text {
    text(content)
        .text_size(px(24.0))
        .font_weight(FontWeight::BOLD)
        .text_color(palette::TEXT)
}

pub fn row() -> View {
    view().flex_row().items_center()
}

/// A press target the size of its icon plus padding.
pub fn icon_button(
    id: &str,
    label: &'static str,
    icon: impl IntoElement,
    on_press: impl Fn() + 'static,
) -> View {
    view()
        .test_id(id)
        .label(label)
        .size(px(26.0))
        .flex_shrink_0()
        .rounded(px(6.0))
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(palette::SIDEBAR_HOVER))
        .on_press(on_press)
        .child(icon)
}

pub fn button(id: &str, label: &'static str, on_press: impl Fn() + 'static) -> View {
    view()
        .test_id(id)
        .h(px(30.0))
        .px_3()
        .rounded(px(7.0))
        .bg(palette::CHIP_BG)
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(palette::BORDER))
        .on_press(on_press)
        .child(body(label).font_weight(FontWeight::MEDIUM))
}

pub fn primary_button(id: &str, label: &'static str, on_press: impl Fn() + 'static) -> View {
    view()
        .test_id(id)
        .h(px(30.0))
        .px_3()
        .rounded(px(7.0))
        .bg(palette::brand())
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(palette::brand_hover()))
        .on_press(on_press)
        .child(
            body(label)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette::ON_BRAND),
        )
}

/// A choice among a few: filled while `selected`.
pub fn chip(
    id: &str,
    label: impl IntoReactive<SharedString>,
    selected: impl Fn() -> bool + 'static,
    on_press: impl Fn() + 'static,
) -> View {
    let selected = computed(selected);
    view()
        .test_id(id)
        .h(px(26.0))
        .px_2()
        .flex_shrink_0()
        .rounded(px(6.0))
        .items_center()
        .justify_center()
        .cursor_pointer()
        .bg(move || if selected.get() { palette::accent_tint() } else { palette::MUTED_BG })
        .on_press(on_press)
        .child(text(label).text_size(px(11.5)).text_color(move || {
            if selected.get() {
                palette::accent_ink()
            } else {
                palette::TEXT_SECONDARY
            }
        }))
}

/// A switch with its label. Without a value it is not known, and cannot be pressed.
pub fn switch(
    id: &str,
    label: &'static str,
    value: impl Fn() -> Option<bool> + 'static,
    on_change: impl Fn(bool) + 'static,
) -> impl IntoElement {
    let value = computed(value);
    let is_on = move || value.get() == Some(true);
    row()
        .test_id(id)
        .role(AccessibilityRole::Switch)
        .label(label)
        .accessibility_state(move || AccessibilityState {
            checked: Some(if is_on() { nsh_core::Checked::True } else { nsh_core::Checked::False }),
            disabled: value.get().is_none(),
            ..AccessibilityState::default()
        })
        .min_h(px(30.0))
        .gap(px(9.0))
        .cursor_pointer()
        .opacity(move || if value.get().is_some() { 1.0_f32 } else { 0.45_f32 })
        .on_press(move || {
            if let Some(on) = value.get_untracked() {
                on_change(!on);
            }
        })
        .child(
            row()
                .w(px(32.0))
                .h(px(18.0))
                .flex_shrink_0()
                .px(px(3.0))
                .rounded_full()
                .justify_end()
                .bg(move || if is_on() { palette::brand() } else { palette::BORDER_STRONG })
                .child(view().size(px(12.0)).rounded_full().bg(palette::ON_BRAND))
                // Pushes the knob to the left while it is off.
                .child(view().w(move || px(if is_on() { 0.0 } else { 14.0 }))),
        )
        .child(body(label).text_size(px(13.5)).flex_shrink(1.0))
}

/// A square to check. Without a value it is not known, and cannot be pressed.
pub fn checkbox(
    id: &str,
    label: &'static str,
    value: impl Fn() -> Option<bool> + 'static,
    on_change: impl Fn(bool) + 'static,
) -> impl IntoElement {
    let value = computed(value);
    let is_on = move || value.get() == Some(true);
    view()
        .test_id(id)
        .role(AccessibilityRole::Checkbox)
        .label(label)
        .accessibility_state(move || AccessibilityState {
            checked: Some(if is_on() { nsh_core::Checked::True } else { nsh_core::Checked::False }),
            disabled: value.get().is_none(),
            ..AccessibilityState::default()
        })
        .size(px(18.0))
        .rounded(px(4.0))
        .border(px(1.5))
        .items_center()
        .justify_center()
        .cursor_pointer()
        .border_color(move || if is_on() { palette::brand() } else { palette::TEXT_MUTED })
        .bg(move || if is_on() { palette::brand() } else { AdaptiveColor::TRANSPARENT })
        .opacity(move || if value.get().is_some() { 1.0_f32 } else { 0.35_f32 })
        .on_press(move || {
            if let Some(on) = value.get_untracked() {
                on_change(!on);
            }
        })
        .child(when(is_on, || icons::check(13.0, palette::ON_BRAND)))
}

/// A dialog over the window; a press outside closes it.
pub fn dialog(id: &str, width: f32, on_close: impl Fn() + 'static, content: View) -> impl IntoElement {
    view()
        .absolute()
        .inset(px(0.0))
        .z_index(120)
        .items_center()
        .px(px(16.0))
        // Higher up in a low window, to fit.
        .pt(|| px((nsh_core::element::window().height.0 * 0.12).clamp(24.0, 96.0)))
        .bg(palette::scrim())
        .on_press(on_close)
        .child(
            content
                .test_id(id)
                .w_full()
                .max_w(px(width))
                .rounded(px(12.0))
                .bg(palette::SURFACE)
                .border_1()
                .border_color(palette::BORDER_STRONG)
                .shadow_2xl()
                .on_press(|| {}),
        )
}

/// The first field of what just opened: typing goes there at once.
pub fn text_field(
    id: &str,
    value: Signal<String>,
    placeholder: &'static str,
    on_submit: impl Fn() + 'static,
) -> impl IntoElement {
    field(id, value, placeholder, true, on_submit)
}

pub fn field(
    id: &str,
    value: Signal<String>,
    placeholder: &'static str,
    auto_focus: bool,
    on_submit: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .h(px(34.0))
        .px_2()
        .rounded(px(7.0))
        .border_1()
        .border_color(palette::BORDER_STRONG)
        .bg(palette::INPUT_BG)
        .justify_center()
        .child(
            input()
                .test_id(id)
                .value(move || value.get())
                .placeholder(placeholder)
                .placeholder_color(color(palette::TEXT_MUTED))
                .text_size(px(13.0))
                .text_color(palette::TEXT)
                .auto_correct(false)
                .auto_focus(auto_focus)
                .on_change(move |v: &str| value.set(v.to_owned()))
                .on_submit(move |_: &str| on_submit()),
        )
}

pub fn swatch(name: Option<&str>) -> AdaptiveColor {
    AdaptiveColor::from(rgb(crate::api::project_color_hex(name)))
}

/// One dot per color name.
pub fn color_choices(value: Signal<String>) -> impl IntoElement {
    row().flex_wrap().gap(px(6.0)).children(COLORS.iter().map(move |name| {
        view()
            .test_id(&format!("color-{name}"))
            .label(*name)
            .size(px(24.0))
            .rounded_full()
            .border_2()
            .border_color(move || {
                if value.get() == *name { palette::TEXT } else { AdaptiveColor::TRANSPARENT }
            })
            .items_center()
            .justify_center()
            .cursor_pointer()
            .on_press(move || value.set((*name).to_owned()))
            .child(view().size(px(14.0)).rounded_full().bg(swatch(Some(name))))
    }))
}

// Menus

fn menu_line(label: String, tone: AdaptiveColor) -> View {
    row()
        .justify_between()
        .gap_3()
        .child(text(label).text_size(px(12.5)).text_color(tone))
}

pub fn item(label: impl Into<String>, on_select: impl Fn() + 'static) -> impl IntoElement {
    menu_item()
        .on_select(on_select)
        .px_2()
        .py(px(5.0))
        .rounded(px(5.0))
        .focus(|s| s.bg(palette::SIDEBAR_HOVER))
        .child(menu_line(label.into(), palette::TEXT))
}

/// An item with a check mark while `checked`.
pub fn check_item(
    label: impl Into<String>,
    checked: bool,
    on_select: impl Fn() + 'static,
) -> impl IntoElement {
    let line = menu_line(label.into(), palette::TEXT);
    menu_item()
        .checked(move || Some(checked))
        .on_select(on_select)
        .px_2()
        .py(px(5.0))
        .rounded(px(5.0))
        .focus(|s| s.bg(palette::SIDEBAR_HOVER))
        .child(if checked {
            line.child(icons::check(12.0, palette::brand()))
        } else {
            line
        })
}

pub fn danger_item(label: &'static str, on_select: impl Fn() + 'static) -> impl IntoElement {
    menu_item()
        .destructive(true)
        .on_select(on_select)
        .px_2()
        .py(px(5.0))
        .rounded(px(5.0))
        .focus(|s| s.bg(palette::DATE_OVERDUE.opacity(0.12)))
        .child(menu_line(label.to_owned(), palette::DATE_OVERDUE))
}

pub fn separator() -> impl IntoElement {
    menu_separator().h(px(1.0)).my_1().bg(palette::BORDER)
}

pub fn nested(label: &'static str, items: Vec<AnyElement>) -> impl IntoElement {
    submenu()
        .trigger(
            row()
                .justify_between()
                .px_2()
                .py(px(5.0))
                .rounded(px(5.0))
                .focus(|s| s.bg(palette::SIDEBAR_HOVER))
                .child(text(label).text_size(px(12.5)).text_color(palette::TEXT))
                .child(icons::chevron_right(12.0, palette::TEXT_MUTED)),
        )
        .children(items)
}

pub fn popup_style(s: StyleRefinement) -> StyleRefinement {
    s.min_w(px(190.0))
        .p_1()
        .rounded(px(9.0))
        .bg(palette::SURFACE)
        .border_1()
        .border_color(palette::BORDER_STRONG)
        .shadow_xl()
}

/// `target` with a context menu, whose items are made only when it opens.
pub fn with_menu(target: impl IntoElement, items: impl Fn() -> Vec<AnyElement> + 'static) -> impl IntoElement {
    let open = signal(false);
    context_menu()
        .popup_style(popup_style)
        .on_open_change(move |event: &ContextMenuEvents| {
            if let ContextMenuEvents::OpenChange(next, _) = event {
                open.set(*next);
            }
        })
        .trigger(target)
        .child(when(move || open.get(), move || view().children(items())))
}

/// `trigger` with a menu below it, whose items are made each time it opens.
pub fn dropdown(trigger: View, items: impl Fn() -> Vec<AnyElement> + 'static) -> impl IntoElement {
    menu()
        .offset(px(4.0))
        .popup_style(popup_style)
        .trigger(trigger)
        .child(when(|| true, move || view().children(items())))
}

/// The three dots that open a menu.
pub fn more_button(
    id: &str,
    label: &'static str,
    items: impl Fn() -> Vec<AnyElement> + 'static,
) -> impl IntoElement {
    let dots = icon_button(id, label, icons::more(16.0, palette::TEXT_SECONDARY), || {});
    dropdown(dots, items)
}

/// The red plus and "Add task", which every list ends with.
pub fn add_line(id: &str, label: &'static str, on_press: impl Fn() + 'static) -> View {
    row()
        .test_id(id)
        .label(label)
        .h(px(36.0))
        .gap(px(10.0))
        .rounded(px(8.0))
        .cursor_pointer()
        .hover(|s| s.bg(palette::ROW_HOVER))
        .on_press(on_press)
        .child(icons::circle_plus(18.0, palette::brand()))
        .child(text(label).text_size(px(14.0)).text_color(palette::TEXT_MUTED))
}

// Drag and drop

/// What a dragged task row carries.
#[derive(Debug, Clone, PartialEq)]
pub struct DraggedTask(pub String);

fn dragged(state: AppState, event: &DragEvent) -> Option<Vec<String>> {
    let DraggedTask(id) = event.value.downcast_ref::<DraggedTask>()?;
    Some(state.with_selection(id))
}

/// Lets tasks be dropped on `target`, which is tinted while one is over it. `on_drop` gets the
/// tasks and whether they were dropped on the lower half.
pub fn drop_target(
    state: AppState,
    key: impl Into<String>,
    target: View,
    on_drop: impl Fn(Vec<String>, bool) + 'static,
) -> View {
    drop_target_with(state, key, target, AdaptiveColor::TRANSPARENT, on_drop)
}

/// The same for a target whose border shows in `border` when nothing is over it.
pub fn drop_target_with(
    state: AppState,
    key: impl Into<String>,
    target: View,
    border: AdaptiveColor,
    on_drop: impl Fn(Vec<String>, bool) + 'static,
) -> View {
    let key: String = key.into();
    let (over, leave, lit) = (key.clone(), key.clone(), key);
    target
        .can_drop(|v: &DragValue| v.downcast_ref::<DraggedTask>().is_some())
        .on_drag_over(move |_: &DragEvent| {
            if state.drop_hint.get_untracked().as_ref() != Some(&over) {
                state.drop_hint.set(Some(over.clone()));
            }
        })
        .on_drag_leave(move |_: &DragEvent| {
            if state.drop_hint.get_untracked().as_ref() == Some(&leave) {
                state.drop_hint.set(None);
            }
        })
        .on_drop(move |event: &DragEvent| {
            state.drop_hint.set(None);
            if let Some(ids) = dragged(state, event) {
                on_drop(ids, event.position.y > event.size.height / 2.0);
            }
        })
        .border_color(move || {
            if state.drop_hint.get().as_ref() == Some(&lit) {
                palette::brand()
            } else {
                border
            }
        })
}

/// Which row of a list below a search field Enter takes: the first match of what is `typed`, or
/// where ↑ and ↓ went from there. Listens for as long as the component that makes it is on screen.
pub fn chosen_row(
    typed: Signal<String>,
    count: impl Fn() -> usize + Copy + 'static,
) -> LinkedSignal<usize> {
    use nsh_core::element::{KeyOptions, on_key_with};
    let at = linked_signal(move || typed.with(|_| 0_usize));
    // The arrows would else move the caret in the field.
    let options =
        KeyOptions { when: nsh_core::keymap::When::Always, repeat: true, ..Default::default() };
    on_key_with("down", options, move |_| {
        at.update(|at| *at = (*at + 1).min(count().saturating_sub(1)));
    });
    on_key_with("up", options, move |_| at.update(|at| *at = at.saturating_sub(1)));
    at
}

/// Scrolls `row` into sight whenever `is_chosen` turns true.
pub fn follow(row: &ElementRef, is_chosen: Memo<bool>) {
    let row = row.clone();
    // The first one starts in sight, and has no layout to scroll to yet.
    let is_new = std::cell::Cell::new(true);
    effect(move || {
        let was_new = is_new.replace(false);
        if is_chosen.get() && !was_new {
            row.reveal(
                nsh_core::RevealOptions::default()
                    .vertical(nsh_core::ScrollAlignment::Nearest)
                    .animated(false),
            );
        }
    });
}
