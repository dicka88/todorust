//! Where one running app keeps its data and which server it talks to.
//!
//! The normal app uses the Todoist API, the macOS Keychain and the on-disk cache. Tests and the
//! demo mode install a config of their own, so they never touch the user's account or files.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::api::DEFAULT_BASE_URL;
use crate::storage::{Cache, TokenError, delete_token, load_token, save_token};

/// Set to `1` to run against the built-in demo server instead of a real account.
pub const DEMO_ENV: &str = "TODORUST_DEMO";

/// Where the API token lives.
#[derive(Clone)]
pub enum TokenStore {
    Keychain,
    Memory(Arc<Mutex<Option<String>>>),
}

impl TokenStore {
    pub fn memory(token: Option<&str>) -> Self {
        Self::Memory(Arc::new(Mutex::new(token.map(str::to_owned))))
    }

    pub fn load(&self) -> Result<Option<String>, TokenError> {
        match self {
            Self::Keychain => load_token(),
            Self::Memory(slot) => Ok(slot.lock().expect("token lock").clone()),
        }
    }

    pub fn save(&self, token: &str) -> Result<(), TokenError> {
        match self {
            Self::Keychain => save_token(token),
            Self::Memory(slot) => {
                *slot.lock().expect("token lock") = Some(token.to_owned());
                Ok(())
            }
        }
    }

    pub fn delete(&self) -> Result<(), TokenError> {
        match self {
            Self::Keychain => delete_token(),
            Self::Memory(slot) => {
                *slot.lock().expect("token lock") = None;
                Ok(())
            }
        }
    }
}

/// Where printed pages go.
#[derive(Clone)]
pub enum Printer {
    /// The system's print panel.
    System,
    Memory(Arc<Mutex<Vec<crate::print::Sheet>>>),
}

#[derive(Clone)]
pub struct AppConfig {
    pub base_url: String,
    /// `None`: the default cache in Application Support.
    pub db_path: Option<PathBuf>,
    pub tokens: TokenStore,
    pub printer: Printer,
    /// How long a deleted task can be restored before the server is told.
    pub undo_window: std::time::Duration,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            base_url: DEFAULT_BASE_URL.to_owned(),
            db_path: None,
            tokens: TokenStore::Keychain,
            printer: Printer::System,
            undo_window: crate::state::UNDO_WINDOW,
        }
    }
}

impl AppConfig {
    /// A config on a fresh demo server with a throwaway cache file.
    pub fn demo() -> Self {
        let server = crate::demo::DemoServer::start();
        let config = Self::isolated(server.base_url(), Some("demo-token"));
        // The demo app runs until the process ends, and so does its server.
        std::mem::forget(server);
        config
    }

    /// A config that shares nothing with the user's account, Keychain or cache.
    pub fn isolated(base_url: String, token: Option<&str>) -> Self {
        use std::sync::atomic::{AtomicU32, Ordering};
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "todorust-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        Self {
            base_url,
            db_path: Some(dir.join("cache.db")),
            tokens: TokenStore::memory(token),
            printer: Printer::Memory(Arc::default()),
            undo_window: crate::state::UNDO_WINDOW,
        }
    }

    pub fn open_cache(&self) -> Result<Cache, crate::storage::CacheError> {
        match &self.db_path {
            Some(path) => Cache::open_path(path),
            None => Cache::open_default(),
        }
    }
}

thread_local! {
    static INSTALLED: RefCell<Option<AppConfig>> = const { RefCell::new(None) };
}

/// Makes `config` the one the next app mounted on this thread uses.
pub fn install(config: AppConfig) {
    INSTALLED.with(|slot| *slot.borrow_mut() = Some(config));
}

/// Whether `nsh test` started this process: a test must never open the user's account. Its
/// headless runner is named `…-test`, its platform hosts keep their data in `…/nsh-test-…`.
fn is_test_host(args: impl IntoIterator<Item = String>) -> bool {
    args.into_iter().enumerate().any(|(i, arg)| {
        if i == 0 { arg.ends_with("-test") } else { arg.contains("/nsh-test-") }
    })
}

/// The installed config, else the demo's when asked for by the environment or under test, else
/// the real one.
pub fn current() -> AppConfig {
    INSTALLED
        .with(|slot| slot.borrow_mut().take())
        .unwrap_or_else(|| {
            let asked = std::env::var(DEMO_ENV).is_ok_and(|v| v == "1");
            if is_test_host(std::env::args()) {
                AppConfig::demo()
            } else if asked {
                AppConfig { printer: Printer::System, ..AppConfig::demo() }
            } else {
                AppConfig::default()
            }
        })
}

impl PartialEq for AppConfig {
    fn eq(&self, other: &Self) -> bool {
        (&self.base_url, &self.db_path) == (&other.base_url, &other.db_path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_test_hosts_are_taken_for_tests() {
        let is = |args: &[&str]| is_test_host(args.iter().map(|a| (*a).to_owned()));
        assert!(is(&["/app/target/debug/nsh-app-todorust-test", "{}"]));
        assert!(is(&["/app/target/debug/x-macos-host", "--data-dir", "/tmp/nsh-test-80725-0"]));
        assert!(!is(&["/app/target/debug/x-macos-host", "--data-dir", "/Users/me/Library/x"]));
        assert!(!is(&["/Applications/Todorust.app/Contents/MacOS/Todorust"]));
    }
}
