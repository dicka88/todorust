//! The keyboard shortcuts (`?`).

use nsh_core::prelude::*;

use crate::state::AppState;
use crate::ui::{icons, palette};

pub fn shortcuts_modal(state: AppState) -> impl IntoElement {
    view()
        .absolute()
        .inset(px(0.0))
        .z_index(125)
        .items_center()
        .justify_center()
        .px(px(16.0))
        .py(px(40.0))
        .bg(AdaptiveColor::new(rgba(0x00000048), rgba(0x00000078)))
        .on_press(move || state.close_shortcuts())
        .child(
            view()
                .test_id("shortcuts-modal")
                .w_full()
                .max_w(px(960.0))
                .max_h_full()
                .rounded(px(12.0))
                .bg(palette::SURFACE)
                .border_1()
                .border_color(palette::BORDER_STRONG)
                .shadow_2xl()
                .overflow_hidden()
                .flex_col()
                .on_press(|| {})
                // Header
                .child(
                    view()
                        .h(px(46.0))
                        .px_4()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .border_b_1()
                        .border_b_color(palette::BORDER)
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(icons::keyboard(16.0, palette::brand()))
                                .child(
                                    text("Keyboard shortcuts")
                                        .text_size(px(14.5))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(palette::TEXT),
                                ),
                        )
                        .child(
                            view()
                                .test_id("shortcuts-close")
                                .size(px(26.0))
                                .rounded(px(6.0))
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(palette::SIDEBAR_HOVER))
                                .on_press(move || state.close_shortcuts())
                                .child(icons::x(14.0, palette::TEXT_SECONDARY)),
                        ),
                )
                // The shortcuts, in three columns that scroll in a low window
                .child(
                    scroll().max_h(px(660.0)).child(view()
                        .p_5()
                        .flex_row()
                        .items_start()
                        .gap_6()
                        .child(
                            view()
                                .flex_1()
                                .flex_col()
                                .gap_4()
                                .child(section(
                                    "GENERAL",
                                    &[
                                        ("Add task", "A"),
                                        ("Add task at the top", "⇧A"),
                                        ("Quick Add", "Q / ⌘N"),
                                        ("Quick Find", "⌘K"),
                                        ("Search this view", "/ or F / ⌘F"),
                                        ("Undo", "⌘Z"),
                                        ("Sync now", "⌘R"),
                                        ("Show or hide sidebar", "M"),
                                        ("Add project", "⌥P / ⇧⌘N"),
                                        ("Settings", "O S / ⌘,"),
                                        ("Print", "⌘P"),
                                        ("Performance", "⌥⌘P"),
                                        ("Theme", "O T / ⌘⇧L"),
                                        ("This list", "? / O H"),
                                    ],
                                ))
                                .child(section(
                                    "GO TO",
                                    &[
                                        ("Today", "H / G T / ⌘2"),
                                        ("Inbox", "G I / ⌘1"),
                                        ("Upcoming", "G U / ⌘3"),
                                        ("Filters & Labels", "G V / ⌘4"),
                                        ("Reporting", "G A / O P / ⌘5"),
                                        ("Back / forward", "⌘[ / ⌘]"),
                                    ],
                                ))
                                .child(section(
                                    "THIS VIEW",
                                    &[
                                        ("List, board, calendar", "⇧V"),
                                        ("Sort by date, priority, name", "D / P / N"),
                                        ("Add section", "S"),
                                        ("Fold or unfold all", "⌘⌥0"),
                                        ("Upcoming: week back / on", "⇧← / ⇧→"),
                                    ],
                                )),
                        )
                        .child(
                            view()
                                .flex_1()
                                .flex_col()
                                .gap_4()
                                .child(section(
                                    "TASKS",
                                    &[
                                        ("Next / previous", "J / K"),
                                        ("Open", "↩ / ⌘E"),
                                        ("Complete", "E"),
                                        ("End a repeating task", "⇧click"),
                                        ("Date / remove date", "T / ⇧T"),
                                        ("Priority", "1 – 4 / Y"),
                                        ("Labels", "L"),
                                        ("Move to…", "V"),
                                        ("Comment", "C"),
                                        ("Select", "X / ⌘click"),
                                        ("Make sub-task / move up", "⌃] / ⌃["),
                                        ("Show or hide sub-tasks", "⇧E"),
                                        ("Show in project", "⇧G"),
                                        ("Copy link", "⌘⇧C"),
                                        ("Delete", "⌘⌫"),
                                    ],
                                ))
                        )
                        .child(
                            view()
                                .flex_1()
                                .flex_col()
                                .gap_4()
                                .child(section(
                                    "QUICK ADD SYNTAX",
                                    &[
                                        ("Assign project", "#Project"),
                                        ("Assign section", "/Section"),
                                        ("Add label", "@label"),
                                        ("Set priority", "p1 – p4"),
                                        ("Deadline", "{jan 5}"),
                                        ("Duration", "for 45min"),
                                        ("Date", "fri · 5 jan · besok"),
                                        ("Relative date", "in 3 days"),
                                        ("Repeating", "every mon · setiap hari"),
                                        ("Time suffix", "at 4pm"),
                                    ],
                                ))
                                .child(
                                    view()
                                        .p_3()
                                        .rounded(px(8.0))
                                        .bg(palette::MUTED_BG)
                                        .flex_col()
                                        .gap(px(4.0))
                                        .child(
                                            text("Example")
                                                .text_size(px(11.0))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(palette::TEXT_SECONDARY),
                                        )
                                        .child(
                                            text("Standup p1 #Work /Daily @team every weekday at 9:30am")
                                                .text_size(px(11.5))
                                                .text_color(palette::TEXT),
                                        ),
                                ),
                        )),
                ),
        )
}

fn section(title: &'static str, rows: &'static [(&'static str, &'static str)]) -> impl IntoElement {
    view()
        .flex_col()
        .gap(px(6.0))
        .child(
            text(title)
                .text_size(px(10.5))
                .font_weight(FontWeight::BOLD)
                .text_color(palette::TEXT_MUTED),
        )
        .children(rows.iter().map(|&(label, keys)| {
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .h(px(22.0))
                .child(
                    text(label)
                        .text_size(px(12.0))
                        .text_color(palette::TEXT),
                )
                .child(
                    view()
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded(px(4.0))
                        .bg(palette::CHIP_BG)
                        .border_1()
                        .border_color(palette::BORDER)
                        .child(
                            text(keys)
                                .text_size(px(10.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(palette::TEXT_SECONDARY),
                        ),
                )
        }))
}
