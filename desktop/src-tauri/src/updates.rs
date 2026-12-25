//! Looks for a newer release, downloads it quietly, and installs it only when the user asks.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::storage::db::Database;

const FIRST_CHECK: Duration = Duration::from_secs(20);
const TICK: Duration = Duration::from_secs(20);
const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
const RETRY_AFTER: Duration = Duration::from_secs(15 * 60);
/// A connection that sends nothing for this long is given up and tried again later.
const STALLED: Duration = Duration::from_secs(60);

type Error = Box<dyn std::error::Error + Send + Sync>;

#[derive(Clone)]
struct ReadyUpdate {
    update: Update,
    file: PathBuf,
}

#[derive(Default)]
pub struct Updates {
    ready: Mutex<Option<ReadyUpdate>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateState {
    pub current_version: String,
    /// Downloaded and checked, waiting for the user.
    pub ready_version: Option<String>,
}

impl Updates {
    pub fn start(app: AppHandle, db: Database) -> Arc<Self> {
        let updates = Arc::new(Self::default());
        if is_installed_copy() {
            let worker = Arc::clone(&updates);
            thread::spawn(move || worker.run(&app, &db));
        }
        updates
    }

    pub fn state(&self, app: &AppHandle) -> UpdateState {
        UpdateState {
            current_version: app.package_info().version.to_string(),
            ready_version: self.ready.lock().as_ref().map(|r| r.update.version.clone()),
        }
    }

    /// Closes the app and opens the installer, which starts the new version. Returns only on failure.
    pub fn install(&self) -> Result<(), Error> {
        let ready = self.ready.lock().clone().ok_or("no update is ready")?;
        ready.update.install(std::fs::read(&ready.file)?)?;
        Ok(())
    }

    fn run(&self, app: &AppHandle, db: &Database) {
        thread::sleep(FIRST_CHECK);
        let mut next_check = Instant::now();
        loop {
            if Instant::now() >= next_check && db.get_settings().is_ok_and(|s| s.auto_update) {
                let wait = match tauri::async_runtime::block_on(self.fetch(app)) {
                    Ok(()) => CHECK_EVERY,
                    // Being offline is normal here, so the user is never told.
                    Err(err) => {
                        eprintln!("[UPDATE] {err}");
                        RETRY_AFTER
                    }
                };
                next_check = Instant::now() + wait;
            }
            thread::sleep(TICK);
        }
    }

    async fn fetch(&self, app: &AppHandle) -> Result<(), Error> {
        let dir = app.path().app_local_data_dir()?.join("updates");
        let updater = app
            .updater_builder()
            .configure_client(|client| client.connect_timeout(STALLED).read_timeout(STALLED))
            .build()?;
        let Some(update) = updater.check().await? else {
            // Nothing newer: what an earlier update left behind is no longer needed.
            keep_only(&dir, None);
            return Ok(());
        };
        if self.ready.lock().as_ref().is_some_and(|r| r.update.version == update.version) {
            return Ok(());
        }

        // Kept on disk, so an update that waits for the user is not downloaded again every launch.
        let file = dir.join(format!("{}.exe", update.version));
        let saved = std::fs::read(&file).is_ok_and(|bytes| update.verify(&bytes).is_ok());
        if !saved {
            let bytes = update.download(|_, _| {}, || {}).await?;
            std::fs::create_dir_all(&dir)?;
            let part = file.with_extension("part");
            std::fs::write(&part, bytes)?;
            std::fs::rename(&part, &file)?;
        }
        let version = update.version.clone();
        *self.ready.lock() = Some(ReadyUpdate { update, file: file.clone() });
        keep_only(&dir, Some(&file));
        app.emit("tasbeeh://update-ready", version)?;
        Ok(())
    }
}

/// The setup file puts its uninstaller beside the app. A copy run from the project folder has none,
/// and an installer would not replace it.
fn is_installed_copy() -> bool {
    std::env::current_exe().is_ok_and(|exe| exe.with_file_name("uninstall.exe").exists())
}

fn keep_only(dir: &Path, keep: Option<&Path>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if keep != Some(entry.path().as_path()) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_waiting_update_stays_on_disk() {
        let dir = std::env::temp_dir().join(format!("tasbeeh-updates-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["2.0.0.exe", "2.1.0.part", "2.1.0.exe"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        let names = || std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect::<Vec<_>>();
        keep_only(&dir, Some(&dir.join("2.1.0.exe")));
        assert_eq!(names(), ["2.1.0.exe"]);
        keep_only(&dir, None);
        assert!(names().is_empty());
        std::fs::remove_dir(&dir).unwrap();
    }

    /// Settings saved by an older version have no such field: updating starts on.
    #[test]
    fn auto_update_is_on_unless_turned_off() {
        let read = |json: &str| serde_json::from_str::<crate::domain::AppSettings>(json).unwrap().auto_update;
        assert!(read("{}"));
        assert!(!read(r#"{"autoUpdate":false}"#));
    }
}
