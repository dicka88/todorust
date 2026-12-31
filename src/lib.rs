//! Todorust: a native macOS client for Todoist, in Rust on NSH.

pub mod api;
pub mod config;
pub mod dates;
pub mod demo;
pub mod filter;
pub mod lists;
pub mod markdown;
pub mod prefs;
pub mod print;
pub mod state;
pub mod storage;
mod ui;
pub mod usage;

use nsh_core::desktop::{TitleBarOptions, TitleBarStyle, WindowAttributes};
use nsh_core::element::desktop::{on_reopen, window as app_window};
use nsh_core::prelude::*;

/// The app's UI set (`nsh.json` `"rust"`).
#[native_module("todorust/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

/// The application's root component.
#[component]
pub fn App() -> impl IntoElement {
    let state = state::AppState::new();
    state.bootstrap();

    // Closing the window leaves the app in the Dock, as macOS apps do. A Dock or
    // Finder click asks to reopen, and nothing shows unless the app does it.
    let shown = signal(true);
    on_reopen(move || shown.set(true));

    app_window()
        .id("main")
        .title("Todorust")
        .attributes({
            let mut tb = TitleBarOptions::default();
            tb.style = TitleBarStyle::Hidden;
            let mut attrs = WindowAttributes::default();
            attrs.title_bar = Some(tb);
            // Everything still fits: the sidebar covers the list, dialogs fill the window.
            attrs.min_size = Some(Some(size(px(480.0), px(520.0))));
            attrs
        })
        .open(shown)
        .on_open_change(move |e| shown.set(e.open))
        .content(move || ui::root_view(state))
}
