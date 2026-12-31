//! What the app uses of the computer, as it runs.

use std::time::Duration;

use nsh_core::prelude::*;

use crate::state::AppState;
use crate::ui::kit::{self, body, icon_button, row, small};
use crate::ui::{icons, palette};
use crate::usage::{KEPT, Sample, bytes_label};

pub fn performance_dialog(state: AppState) -> impl IntoElement {
    state.measure_usage();
    let _ = set_interval(Duration::from_secs(1), move || state.measure_usage());
    let close = move || state.performance_open.set(false);
    let copied = signal(false);
    kit::dialog(
        "performance",
        560.0,
        close,
        view()
            .p_5()
            .gap_4()
            .child(
                row()
                    .justify_between()
                    .child(body("Performance").text_size(px(16.0)).font_weight(FontWeight::BOLD))
                    .child(icon_button(
                        "performance-close",
                        "Close",
                        icons::x(14.0, palette::TEXT_SECONDARY),
                        close,
                    )),
            )
            .child(
                row()
                    .gap_3()
                    .child(chart(
                        state,
                        "performance-cpu",
                        "CPU",
                        |s| format!("{:.1}%", s.cpu_percent),
                        |s| s.cpu_percent,
                        10.0,
                    ))
                    .child(chart(
                        state,
                        "performance-memory",
                        "Memory",
                        |s| bytes_label(s.reading.memory),
                        |s| s.reading.memory as f32,
                        1.0,
                    )),
            )
            .child(view().test_id("performance-lines").child(each(
                // The first two have their charts.
                move || state.usage_lines().into_iter().skip(2).collect::<Vec<_>>(),
                |(name, _)| *name,
                |line, _| {
                    row()
                        .justify_between()
                        .py(px(7.0))
                        .border_b_1()
                        .border_b_color(palette::BORDER)
                        .child(body(move || line.get().0).text_color(palette::TEXT_SECONDARY))
                        .child(body(move || line.get().1).font_weight(FontWeight::MEDIUM))
                },
            )))
            .child(
                row()
                    .justify_between()
                    .gap_3()
                    .child(small("Of Todorust alone. 100% is one processor core.").flex_1())
                    .child(
                        view()
                            .test_id("performance-copy")
                            .h(px(30.0))
                            .px_3()
                            .rounded(px(7.0))
                            .bg(palette::CHIP_BG)
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(palette::BORDER))
                            .on_press(move || {
                                let _ = set_clipboard_text(state.usage_report());
                                copied.set(true);
                            })
                            .child(body(move || if copied.get() { "Copied" } else { "Copy report" })),
                    ),
            ),
    )
}

/// The latest value over bars of those before it, against the highest of them, or `least`.
fn chart(
    state: AppState,
    id: &str,
    title: &'static str,
    label: fn(&Sample) -> String,
    value: fn(&Sample) -> f32,
    least: f32,
) -> impl IntoElement {
    const HEIGHT: f32 = 56.0;
    let heights = computed(move || {
        state.usage.with(|samples| {
            let top = samples.iter().map(value).fold(least, f32::max);
            let mut heights = vec![0.0; KEPT - samples.len().min(KEPT)];
            heights.extend(samples.iter().map(|s| (value(s) / top * HEIGHT).max(1.0)));
            heights
        })
    });
    view()
        .flex_1()
        .min_w(px(0.0))
        .p_3()
        .gap(px(3.0))
        .rounded(px(9.0))
        .border_1()
        .border_color(palette::BORDER)
        .child(small(title))
        .child(
            text(move || state.usage.with(|s| s.last().map(label)).unwrap_or_else(|| "–".to_owned()))
                .test_id(id)
                .text_size(px(20.0))
                .font_weight(FontWeight::BOLD)
                .text_color(palette::TEXT),
        )
        .child(row().h(px(HEIGHT)).items_end().gap(px(1.0)).children((0..KEPT).map(move |i| {
            view()
                .flex_1()
                .h(move || px(heights.with(|h| h[i])))
                .rounded(px(1.0))
                .bg(palette::brand())
        })))
}
