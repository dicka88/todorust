//! The logo, the Today icon with the day of the month, and Lucide icons.
//!
//! Static SVG data URIs are pre-encoded once via `LazyLock<String>` so repeated task rows,
//! chips, and sidebar items pay zero formatting/encoding cost on mount.

use std::sync::LazyLock;

use nsh_core::element::ImageSrc;
use nsh_core::prelude::*;

fn encode_svg(inner: &str) -> String {
    let markup = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round">{inner}</svg>"#
    );
    use std::fmt::Write;
    let mut uri = String::with_capacity(markup.len() + 32);
    uri.push_str("data:image/svg+xml,");
    for b in markup.bytes() {
        if b.is_ascii_alphanumeric() || b" -._~!$'()*+,;=:@/?".contains(&b) {
            uri.push(b as char);
        } else {
            let _ = write!(uri, "%{b:02X}");
        }
    }
    uri
}

macro_rules! cached_icon {
    ($fn_name:ident, $inner:expr) => {
        pub fn $fn_name(size: f32, color: impl IntoReactive<AdaptiveColor>) -> impl IntoElement {
            static URI: LazyLock<String> = LazyLock::new(|| encode_svg($inner));
            svg(ImageSrc::from(URI.as_str()))
                .size(px(size))
                .flex_shrink_0()
                .text_color(color)
        }
    };
}

/// Todorust's mark: an open ring closed by a check.
pub fn logo(size: f32) -> impl IntoElement {
    static MARKUP: LazyLock<ImageSrc> =
        LazyLock::new(|| ImageSrc::svg_markup(include_str!("../../assets/icon.svg")));
    image(MARKUP.clone()).size(px(size)).flex_shrink_0()
}

/// The Today icon, displaying the real day-of-month number inside a calendar frame
/// using native SF Pro system text for crisp Retina rendering and zero SVG font warnings.
pub fn today_calendar(
    day: u32,
    size: f32,
    tint: impl IntoReactive<AdaptiveColor> + Clone + 'static,
) -> impl IntoElement {
    static FRAME: LazyLock<ImageSrc> = LazyLock::new(|| {
        ImageSrc::svg_markup(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none">
  <rect x="2.5" y="3.5" width="19" height="17.5" rx="3.2" stroke="currentColor" stroke-width="1.65"/>
  <line x1="2.5" y1="8.0" x2="21.5" y2="8.0" stroke="currentColor" stroke-width="1.35"/>
</svg>"#,
        )
    });
    let tint_text = tint.clone();
    view()
        .size(px(size))
        .relative()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .child(svg(FRAME.clone()).size(px(size)).text_color(tint))
        .child(
            view()
                .absolute()
                .inset(px(0.0))
                .pt(px(size * 0.25))
                .items_center()
                .justify_center()
                .child(
                    text(day.to_string())
                        .text_size(px(size * 0.45))
                        .font_weight(FontWeight::BOLD)
                        .text_color(tint_text),
                ),
        )
}

/// Crisp filled flag icon with explicit hex color (cached for P1/P2/P3).
pub fn flag_filled_hex(size: f32, hex: u32) -> impl IntoElement {
    static P1: LazyLock<ImageSrc> = LazyLock::new(|| flag_src(0xd1453b));
    static P2: LazyLock<ImageSrc> = LazyLock::new(|| flag_src(0xeb8909));
    static P3: LazyLock<ImageSrc> = LazyLock::new(|| flag_src(0x246fe0));
    fn flag_src(hex: u32) -> ImageSrc {
        let markup = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="#{hex:06x}" stroke="#{hex:06x}" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M4 15s1-1 4-1 5 2 8 2 4-1 4-1V3s-1 1-4 1-5-2-8-2-4 1-4 1z"/><line x1="4" x2="4" y1="22" y2="15"/></svg>"##
        );
        ImageSrc::svg_markup(&markup)
    }
    let src = match hex {
        0xd1453b => P1.clone(),
        0xeb8909 => P2.clone(),
        0x246fe0 => P3.clone(),
        _ => flag_src(hex),
    };
    image(src).size(px(size)).flex_shrink_0()
}

cached_icon!(
    circle_user,
    r#"<circle cx="12" cy="12" r="10"/><circle cx="12" cy="10" r="3"/><path d="M7 20.662V19a2 2 0 0 1 2-2h6a2 2 0 0 1 2 2v1.662"/>"#
);
cached_icon!(
    palette_icon,
    r#"<circle cx="13.5" cy="6.5" r=".5"/><circle cx="17.5" cy="10.5" r=".5"/><circle cx="8.5" cy="7.5" r=".5"/><circle cx="6.5" cy="12.5" r=".5"/><path d="M12 2C6.5 2 2 6.5 2 12s4.500 10 10 10c.926 0 1.648-.746 1.648-1.688 0-.437-.180-.835-.437-1.125-.290-.289-.438-.652-.438-1.125a1.640 1.640 0 0 1 1.668-1.668h1.996c3.051 0 5.555-2.503 5.555-5.554C21.965 6.012 17.461 2 12 2z"/>"#
);
cached_icon!(
    trending_up,
    r#"<path d="M22 7 13.5 15.5 8.5 10.500 2 17"/><path d="M16 7h6v6"/>"#
);
cached_icon!(
    alarm_clock,
    r#"<circle cx="12" cy="13" r="8"/><path d="M12 9v4l2 2"/><path d="M5 3 2 6"/><path d="m22 6-3-3"/><path d="M6.380 18.700 4 21"/><path d="M17.640 18.670 20 21"/>"#
);
cached_icon!(
    bell,
    r#"<path d="M10.268 21a2 2 0 0 0 3.464 0"/><path d="M3.262 15.326A1 1 0 0 0 4 17h16a1 1 0 0 0 .740-1.673C19.410 13.956 18 12.499 18 8A6 6 0 0 0 6 8c0 4.499-1.411 5.956-2.738 7.326"/>"#
);
cached_icon!(
    mail,
    r#"<rect width="20" height="16" x="2" y="4" rx="2"/><path d="m22 7-8.970 5.700a1.940 1.940 0 0 1-2.060 0L2 7"/>"#
);
cached_icon!(
    smartphone,
    r#"<rect width="14" height="20" x="5" y="2" rx="2"/><path d="M12 18h.010"/>"#
);
cached_icon!(
    gauge,
    r#"<path d="m12 14 4-4"/><path d="M3.340 19a10 10 0 1 1 17.320 0"/>"#
);
cached_icon!(check, r#"<path d="M20 6 9 17l-5-5" stroke-width="2.4"/>"#);
cached_icon!(
    calendar,
    r#"<path d="M8 2v4"/><path d="M16 2v4"/><rect width="18" height="18" x="3" y="4" rx="2"/><path d="M3 10h18"/>"#
);
cached_icon!(
    calendar_days,
    r#"<path d="M8 2v4"/><path d="M16 2v4"/><rect width="18" height="18" x="3" y="4" rx="2"/><path d="M3 10h18"/><path d="M8 14h.01"/><path d="M12 14h.01"/><path d="M16 14h.01"/><path d="M8 18h.01"/><path d="M12 18h.01"/><path d="M16 18h.01"/>"#
);
cached_icon!(
    inbox,
    r#"<polyline points="22 12 16 12 14 15 10 15 8 12 2 12"/><path d="M5.45 5.11 2 12v6a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-6l-3.45-6.89A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11z"/>"#
);
cached_icon!(
    flag,
    r#"<path d="M4 15s1-1 4-1 5 2 8 2 4-1 4-1V3s-1 1-4 1-5-2-8-2-4 1-4 1z"/><line x1="4" x2="4" y1="22" y2="15"/>"#
);
cached_icon!(
    target,
    r#"<circle cx="12" cy="12" r="10"/><circle cx="12" cy="12" r="6"/><circle cx="12" cy="12" r="2"/>"#
);
cached_icon!(
    hash,
    r#"<line x1="4" x2="20" y1="9" y2="9"/><line x1="4" x2="20" y1="15" y2="15"/><line x1="10" x2="8" y1="3" y2="21"/><line x1="16" x2="14" y1="3" y2="21"/>"#
);
cached_icon!(
    tag,
    r#"<path d="M12.586 2.586A2 2 0 0 0 11.172 2H4a2 2 0 0 0-2 2v7.172a2 2 0 0 0 .586 1.414l8.704 8.704a2.426 2.426 0 0 0 3.42 0l6.58-6.58a2.426 2.426 0 0 0 0-3.42z"/><circle cx="7.5" cy="7.5" r=".75" fill="currentColor"/>"#
);
cached_icon!(
    search,
    r#"<circle cx="11" cy="11" r="8"/><path d="m21 21-4.3-4.3"/>"#
);
cached_icon!(plus, r#"<path d="M5 12h14"/><path d="M12 5v14"/>"#);
cached_icon!(
    panel_left,
    r#"<rect width="18" height="18" x="3" y="3" rx="3"/><path d="M9 3v18"/>"#
);
cached_icon!(chevron_down, r#"<path d="m6 9 6 6 6-6"/>"#);
cached_icon!(chevron_right, r#"<path d="m9 18 6-6-6-6"/>"#);
cached_icon!(
    refresh_cw,
    r#"<path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/><path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16"/><path d="M8 16H3v5"/>"#
);
cached_icon!(
    trash_2,
    r#"<path d="M3 6h18"/><path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6"/><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"/><line x1="10" x2="10" y1="11" y2="17"/><line x1="14" x2="14" y1="11" y2="17"/>"#
);
cached_icon!(
    pencil,
    r#"<path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z"/>"#
);
cached_icon!(x, r#"<path d="M18 6 6 18"/><path d="m6 6 12 12"/>"#);
cached_icon!(
    sun,
    r#"<circle cx="12" cy="12" r="4"/><path d="M12 2v2"/><path d="M12 20v2"/><path d="m4.93 4.93 1.41 1.41"/><path d="m17.66 17.66 1.41 1.41"/><path d="M2 12h2"/><path d="M20 12h2"/><path d="m6.34 17.66-1.41 1.41"/><path d="m19.07 4.93-1.41 1.41"/>"#
);
cached_icon!(moon, r#"<path d="M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z"/>"#);
cached_icon!(
    monitor,
    r#"<rect width="20" height="14" x="2" y="3" rx="2"/><line x1="8" x2="16" y1="21" y2="21"/><line x1="12" x2="12" y1="17" y2="21"/>"#
);
cached_icon!(
    log_out,
    r#"<path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4"/><polyline points="16 17 21 12 16 7"/><line x1="21" x2="9" y1="12" y2="12"/>"#
);
cached_icon!(
    alert_circle,
    r#"<circle cx="12" cy="12" r="10"/><line x1="12" x2="12" y1="8" y2="12"/><line x1="12" x2="12.01" y1="16" y2="16"/>"#
);
cached_icon!(
    check_circle_2,
    r#"<circle cx="12" cy="12" r="10"/><path d="m9 12 2 2 4-4"/>"#
);
cached_icon!(
    layers,
    r#"<path d="m12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83Z"/><path d="m22 17.65-9.17 4.16a2 2 0 0 1-1.66 0L2 17.65"/><path d="m22 12.65-9.17 4.16a2 2 0 0 1-1.66 0L2 12.65"/>"#
);
cached_icon!(
    align_left,
    r#"<path d="M15 12H3"/><path d="M17 18H3"/><path d="M21 6H3"/>"#
);
cached_icon!(
    folder,
    r#"<path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/>"#
);
cached_icon!(
    key_round,
    r#"<path d="M2.586 17.414A2 2 0 0 0 2 18.828V21a1 1 0 0 0 1 1h3a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h1a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h.172a2 2 0 0 0 1.414-.586l.814-.814a6.5 6.5 0 1 0-4-4z"/><circle cx="16.5" cy="7.5" r=".5" fill="currentColor"/>"#
);
cached_icon!(
    columns_3,
    r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M9 3v18"/><path d="M15 3v18"/>"#
);
cached_icon!(
    list_icon,
    r#"<line x1="8" x2="21" y1="6" y2="6"/><line x1="8" x2="21" y1="12" y2="12"/><line x1="8" x2="21" y1="18" y2="18"/><line x1="3" x2="3.01" y1="6" y2="6"/><line x1="3" x2="3.01" y1="12" y2="12"/><line x1="3" x2="3.01" y1="18" y2="18"/>"#
);
cached_icon!(
    rotate_ccw,
    r#"<path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/>"#
);
cached_icon!(
    git_branch,
    r#"<line x1="6" x2="6" y1="3" y2="15"/><circle cx="18" cy="6" r="3"/><circle cx="6" cy="18" r="3"/><path d="M18 9a9 9 0 0 1-9 9"/>"#
);
cached_icon!(
    info,
    r#"<circle cx="12" cy="12" r="10"/><path d="M12 16v-4"/><path d="M12 8h.01"/>"#
);
cached_icon!(
    star,
    r#"<polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2"/>"#
);
cached_icon!(
    repeat,
    r#"<path d="m17 2 4 4-4 4"/><path d="M3 11v-1a4 4 0 0 1 4-4h14"/><path d="m7 22-4-4 4-4"/><path d="M21 13v1a4 4 0 0 1-4 4H3"/>"#
);
cached_icon!(
    sliders_horizontal,
    r#"<line x1="21" x2="14" y1="4" y2="4"/><line x1="10" x2="3" y1="4" y2="4"/><line x1="21" x2="12" y1="12" y2="12"/><line x1="8" x2="3" y1="12" y2="12"/><line x1="21" x2="16" y1="20" y2="20"/><line x1="12" x2="3" y1="20" y2="20"/><line x1="14" x2="14" y1="2" y2="6"/><line x1="8" x2="8" y1="10" y2="14"/><line x1="16" x2="16" y1="18" y2="22"/>"#
);
cached_icon!(
    keyboard,
    r#"<path d="M10 8h.01"/><path d="M12 12h.01"/><path d="M14 8h.01"/><path d="M16 12h.01"/><path d="M18 8h.01"/><path d="M6 8h.01"/><path d="M7 16h10"/><path d="M8 12h.01"/><rect width="20" height="16" x="2" y="4" rx="2"/>"#
);

/// Crisp filled star icon for favorite projects.
pub fn star_filled_gold(size: f32) -> impl IntoElement {
    static SRC: LazyLock<ImageSrc> = LazyLock::new(|| {
        ImageSrc::svg_markup(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="#eb8909" stroke="#eb8909" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2"/></svg>"##,
        )
    });
    image(SRC.clone()).size(px(size)).flex_shrink_0()
}

cached_icon!(chevron_up, r#"<path d="m18 15-6-6-6 6"/>"#);
cached_icon!(minus, r#"<path d="M5 12h14"/>"#);
cached_icon!(arrow_up, r#"<path d="m5 12 7-7 7 7" stroke-width="2.4"/><path d="M12 19V5" stroke-width="2.4"/>"#);
cached_icon!(circle_plus, r#"<circle cx="12" cy="12" r="10"/><path d="M8 12h8"/><path d="M12 8v8"/>"#);
cached_icon!(circle_help, r#"<circle cx="12" cy="12" r="10"/><path d="M9.09 9a3 3 0 0 1 5.83 1c0 2-3 3-3 3"/><path d="M12 17h.01"/>"#);
cached_icon!(
    more,
    r#"<circle cx="12" cy="12" r="1.8"/><circle cx="19.5" cy="12" r="1.8"/><circle cx="4.5" cy="12" r="1.8"/>"#
);
cached_icon!(
    grid,
    r#"<rect x="3" y="3" width="7" height="7" rx="2"/><rect x="14" y="3" width="7" height="7" rx="2"/><rect x="14" y="14" width="7" height="7" rx="2"/><rect x="3" y="14" width="7" height="7" rx="2"/>"#
);
cached_icon!(chevron_left, r#"<path d="m15 18-6-6 6-6"/>"#);
cached_icon!(
    settings,
    r#"<path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z"/><circle cx="12" cy="12" r="3"/>"#
);
cached_icon!(
    activity,
    r#"<rect width="18" height="18" x="3" y="3" rx="3"/><path d="M7 12h2l2-4 2 8 2-4h2"/>"#
);
cached_icon!(
    printer,
    r#"<path d="M6 18H4a2 2 0 0 1-2-2v-5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2v5a2 2 0 0 1-2 2h-2"/><path d="M6 9V3h12v6"/><rect width="12" height="8" x="6" y="14"/>"#
);

/// A ring that fills clockwise from the top as `part` goes from 0 to 1.
pub fn progress_ring(size: f32, part: impl Fn() -> f32 + 'static) -> impl IntoElement {
    let arc = computed(move || ring_path(part()));
    let layer = |inner: String| ImageSrc::from(encode_svg(&inner));
    view()
        .size(px(size))
        .flex_shrink_0()
        .relative()
        .child(
            svg(layer(r#"<circle cx="12" cy="12" r="10.5"/>"#.to_owned()))
                .absolute()
                .size(px(size))
                .text_color(crate::ui::palette::BORDER_STRONG),
        )
        .child(
            svg(move || layer(format!(r#"<path d="{}"/>"#, arc.get())))
                .absolute()
                .size(px(size))
                .text_color(crate::ui::palette::brand()),
        )
}

fn ring_path(part: f32) -> String {
    const R: f32 = 10.5;
    let part = part.clamp(0.0, 1.0);
    if part <= 0.0 {
        return "M0 0".to_owned();
    }
    // An arc cannot end where it starts, so a full ring stops just short of it.
    let angle = part.min(0.9999) * std::f32::consts::TAU;
    let (x, y) = (12.0 + R * angle.sin(), 12.0 - R * angle.cos());
    let large = u8::from(part > 0.5);
    format!("M12 {} A{R} {R} 0 {large} 1 {x:.3} {y:.3}", 12.0 - R)
}
