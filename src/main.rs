//! Runs the Rust application directly on the machine's native backend.

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
use nsh_platform_linux as platform;
#[cfg(target_os = "macos")]
use nsh_platform_macos as platform;
#[cfg(target_os = "windows")]
use nsh_platform_windows as platform;

#[cfg(target_os = "macos")]
fn resolve_app_icon() -> Option<std::path::PathBuf> {
    let manifest_icon = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/icon.png"));
    if manifest_icon.exists() {
        return Some(manifest_icon);
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent() {
            for candidate in [
                dir.join("assets/icon.png"),
                dir.join("../Resources/icon.png"),
            ] {
                if candidate.exists() {
                    return Some(candidate);
                }
            }
        }
    let cwd_icon = std::path::PathBuf::from("assets/icon.png");
    cwd_icon.exists().then_some(cwd_icon)
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn main() -> impl std::process::Termination {
    env_logger::init();
    platform::run_app(
        platform::AppSource::Rust(platform::Root::of::<todorust::App>()),
        platform::AppOptions {
            title: "Todorust".to_owned(),
            #[cfg(target_os = "macos")]
            icon: resolve_app_icon(),
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            app_id: "dev.nsh.todoist".to_owned(),
            size: (1160, 740),
            ..Default::default()
        },
    )
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
compile_error!(
    "Run this binary on macOS, Windows or Linux; use the TSX entry with nsh run for iOS and Android."
);
