//! Todorust's colors, light and dark: warm whites and plain grays with one accent, which the user
//! chooses.

use std::cell::Cell;

use nsh_core::prelude::{AdaptiveColor, rgba};

use crate::prefs::Accent;

/// The colors of an accent. White reads on `brand` and `brand_hover`, and `ink` on `tint`.
#[derive(Clone, Copy)]
pub struct Colors {
    pub brand: AdaptiveColor,
    pub brand_hover: AdaptiveColor,
    /// Behind the open view in the sidebar.
    pub tint: AdaptiveColor,
    /// Text and icons on it, and small text in the accent.
    pub ink: AdaptiveColor,
    /// Behind a selected task.
    pub row: AdaptiveColor,
}

pub const fn colors(accent: Accent) -> Colors {
    const fn of(c: [(u32, u32); 5]) -> Colors {
        const fn tone(c: (u32, u32)) -> AdaptiveColor {
            AdaptiveColor::rgb(c.0, c.1)
        }
        Colors { brand: tone(c[0]), brand_hover: tone(c[1]), tint: tone(c[2]), ink: tone(c[3]), row: tone(c[4]) }
    }
    match accent {
        Accent::Red => of([
            (0xdc4c3e, 0xde4c4a), (0xc3392c, 0xe8625c), (0xffefe5, 0x472525), (0xa81f00, 0xff7066), (0xfff6f0, 0x332323),
        ]),
        Accent::Moonstone => of([
            (0x5f6f86, 0x62758f), (0x4f5e73, 0x74879f), (0xe9edf2, 0x2c333c), (0x45556b, 0x9fb0c8), (0xf3f5f8, 0x25292e),
        ]),
        Accent::Tangerine => of([
            (0xa85a10, 0xad5e14), (0x8f4b0b, 0xc06e22), (0xfbebda, 0x40301f), (0x8a4706, 0xeba25c), (0xfdf5ec, 0x2d2720),
        ]),
        Accent::Kale => of([
            (0x4b7a41, 0x4e8045), (0x3e6736, 0x5f9255), (0xe6f0e2, 0x27352a), (0x375f2f, 0x8fc285), (0xf2f8f0, 0x222a22),
        ]),
        Accent::Blueberry => of([
            (0x1f6db8, 0x2673c2), (0x195a99, 0x3a86d3), (0xe2effb, 0x1f3247), (0x17568f, 0x6fb3f2), (0xf0f7fd, 0x1e2832),
        ]),
        Accent::Lavender => of([
            (0x6b5bb5, 0x7462be), (0x594a9c, 0x8674ce), (0xece9f9, 0x322d47), (0x52449a, 0xb0a2f0), (0xf6f4fc, 0x272434),
        ]),
        Accent::Raspberry => of([
            (0xc0396a, 0xc9406f), (0xa52e59, 0xd8557f), (0xfce6ee, 0x43242f), (0x9c2450, 0xf58caf), (0xfdf2f6, 0x2e2126),
        ]),
    }
}

thread_local! {
    static ACCENT: Cell<Accent> = const { Cell::new(Accent::Red) };
}

/// Draws with `accent` from now on. What is on screen has to be drawn anew: the root view does,
/// when the preference changes.
pub fn use_accent(accent: Accent) {
    ACCENT.set(accent);
}

fn now() -> Colors {
    colors(ACCENT.get())
}

/// The accent.
pub fn brand() -> AdaptiveColor {
    now().brand
}

pub fn brand_hover() -> AdaptiveColor {
    now().brand_hover
}

/// Behind the open view in the sidebar, and what is chosen.
pub fn accent_tint() -> AdaptiveColor {
    now().tint
}

/// On that, and small text in the accent.
pub fn accent_ink() -> AdaptiveColor {
    now().ink
}

pub fn row_selected() -> AdaptiveColor {
    now().row
}

/// Main workspace canvas.
pub const BG: AdaptiveColor = AdaptiveColor::rgb(0xffffff, 0x1e1e1e);
/// Sidebar background.
pub const SIDEBAR_BG: AdaptiveColor = AdaptiveColor::rgb(0xfcfaf8, 0x282828);
/// Active segment pill inside the theme switcher (crisp in both Light & Dark).
pub const SEGMENT_ACTIVE: AdaptiveColor = AdaptiveColor::rgb(0xffffff, 0x4a4a4a);
/// Sidebar item hover background.
pub const SIDEBAR_HOVER: AdaptiveColor = AdaptiveColor::rgb(0xf2efed, 0x333333);

/// Elevated card / modal / inspector surface.
pub const SURFACE: AdaptiveColor = AdaptiveColor::rgb(0xffffff, 0x2a2a2a);
/// A task on a board, and the lines around and in it.
pub const CARD: AdaptiveColor = AdaptiveColor::rgb(0xffffff, 0x242424);
pub const CARD_BORDER: AdaptiveColor = AdaptiveColor::rgb(0xe6e2df, 0x363636);
/// Subtle task row hover surface.
pub const ROW_HOVER: AdaptiveColor = AdaptiveColor::rgb(0xfaf8f6, 0x252525);
/// Input field surface.
pub const INPUT_BG: AdaptiveColor = AdaptiveColor::rgb(0xffffff, 0x1e1e1e);
/// Soft chip/pill background.
pub const CHIP_BG: AdaptiveColor = AdaptiveColor::rgb(0xf2efed, 0x363636);
/// Search bar / recessed background.
pub const MUTED_BG: AdaptiveColor = AdaptiveColor::rgb(0xf2efed, 0x303030);

/// Hairline divider / subtle border.
pub const BORDER: AdaptiveColor = AdaptiveColor::rgb(0xece8e5, 0x363636);
/// Stronger border (focused editor card / modal).
pub const BORDER_STRONG: AdaptiveColor = AdaptiveColor::rgb(0xd6d1cd, 0x4d4d4d);

/// Primary ink.
pub const TEXT: AdaptiveColor = AdaptiveColor::rgb(0x202020, 0xf5f5f5);
/// Secondary ink.
pub const TEXT_SECONDARY: AdaptiveColor = AdaptiveColor::rgb(0x5c5855, 0xb3b3b3);
/// Muted / placeholder ink.
pub const TEXT_MUTED: AdaptiveColor = AdaptiveColor::rgb(0x736e6a, 0x969696);

/// Text and icons on the accent.
pub const ON_BRAND: AdaptiveColor = AdaptiveColor::rgb(0xffffff, 0xffffff);
/// Behind dialogs.
pub fn scrim() -> AdaptiveColor {
    AdaptiveColor::new(rgba(0x00000044), rgba(0x00000074))
}

/// Dates by how near they are.
pub const DATE_OVERDUE: AdaptiveColor = AdaptiveColor::rgb(0xd1453b, 0xf87171);
pub const DATE_TODAY: AdaptiveColor = AdaptiveColor::rgb(0x058527, 0x37b45a);
pub const DATE_TOMORROW: AdaptiveColor = AdaptiveColor::rgb(0xad6200, 0xfbbf24);
pub const DATE_UPCOMING: AdaptiveColor = AdaptiveColor::rgb(0x692ec2, 0xa78bfa);

/// Finished work.
pub const DONE: AdaptiveColor = DATE_TODAY;

/// Hard deadline accent.
pub const DEADLINE_TEXT: AdaptiveColor = AdaptiveColor::rgb(0xb45309, 0xfbbf24);

/// Floating Undo toast (dark even in light mode).
pub const TOAST_BG: AdaptiveColor = AdaptiveColor::rgb(0x282828, 0x363636);
pub const TOAST_TEXT: AdaptiveColor = AdaptiveColor::rgb(0xffffff, 0xf5f5f5);
pub const TOAST_UNDO: AdaptiveColor = AdaptiveColor::rgb(0xff9a90, 0xff9a90);
