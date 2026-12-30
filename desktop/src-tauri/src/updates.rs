//! Looks for a newer release, downloads it with progress reporting, and installs it only when the user asks.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::config::{is_installed_copy, is_msix_package};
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

#[derive(Debug, Clone)]
struct UpdateProgress {
    status: String,
    available_version: Option<String>,
    progress_percent: Option<u8>,
    error_message: Option<String>,
}

impl Default for UpdateProgress {
    fn default() -> Self {
        Self {
            status: "idle".to_string(),
            available_version: None,
            progress_percent: None,
            error_message: None,
        }
    }
}

pub struct Updates {
    ready: Mutex<Option<ReadyUpdate>>,
    progress: Mutex<UpdateProgress>,
    checking: AtomicBool,
}

impl Default for Updates {
    fn default() -> Self {
        Self {
            ready: Mutex::new(None),
            progress: Mutex::new(UpdateProgress::default()),
            checking: AtomicBool::new(false),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateState {
    pub current_version: String,
    /// "idle" | "checking" | "downloading" | "ready" | "up_to_date" | "error"
    pub status: String,
    pub available_version: Option<String>,
    /// Downloaded and checked, waiting for the user.
    pub ready_version: Option<String>,
    pub progress_percent: Option<u8>,
    pub error_message: Option<String>,
    /// True when installed from Microsoft Store (MSIX); updates are managed by the Store.
    pub managed_by_store: bool,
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
        let ready_version = self.ready.lock().as_ref().map(|r| r.update.version.clone());
        let progress = self.progress.lock().clone();
        UpdateState {
            current_version: app.package_info().version.to_string(),
            status: if ready_version.is_some() {
                "ready".to_string()
            } else {
                progress.status
            },
            available_version: ready_version.clone().or(progress.available_version),
            ready_version,
            progress_percent: progress.progress_percent,
            error_message: progress.error_message,
            managed_by_store: is_msix_package(),
        }
    }

    /// Triggers an immediate manual update check from Settings without blocking the UI thread.
    pub fn check_now(self: &Arc<Self>, app: AppHandle) -> UpdateState {
        if is_msix_package() || self.ready.lock().is_some() {
            return self.state(&app);
        }
        if !is_installed_copy() {
            self.set_progress(
                &app,
                UpdateProgress {
                    status: "up_to_date".to_string(),
                    available_version: None,
                    progress_percent: None,
                    error_message: None,
                },
            );
            return self.state(&app);
        }
        if self
            .checking
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return self.state(&app);
        }
        self.set_progress(
            &app,
            UpdateProgress {
                status: "checking".to_string(),
                available_version: None,
                progress_percent: None,
                error_message: None,
            },
        );
        let worker = Arc::clone(self);
        let thread_app = app.clone();
        thread::spawn(move || {
            let res = tauri::async_runtime::block_on(worker.fetch(&thread_app, true));
            worker.checking.store(false, Ordering::SeqCst);
            if let Err(err) = res {
                crate::logger::log("UPDATE", &format!("Manual check failed: {err}"));
                worker.set_progress(
                    &thread_app,
                    UpdateProgress {
                        status: "error".to_string(),
                        available_version: None,
                        progress_percent: None,
                        error_message: Some(
                            "تعذر التحقق من التحديثات. تأكد من الاتصال بالإنترنت.".to_string(),
                        ),
                    },
                );
            }
        });
        self.state(&app)
    }

    /// Closes the app and opens the installer, which starts the new version. Returns only on failure.
    pub fn install(&self) -> Result<(), Error> {
        let ready = self.ready.lock().clone().ok_or("no update is ready")?;
        ready.update.install(std::fs::read(&ready.file)?)?;
        Ok(())
    }

    fn set_progress(&self, app: &AppHandle, next: UpdateProgress) {
        *self.progress.lock() = next;
        let _ = app.emit("tasbeeh://update-state", self.state(app));
    }

    fn run(&self, app: &AppHandle, db: &Database) {
        thread::sleep(FIRST_CHECK);
        let mut next_check = Instant::now();
        loop {
            if Instant::now() >= next_check && db.get_settings().is_ok_and(|s| s.auto_update) {
                if self
                    .checking
                    .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
                {
                    let wait = match tauri::async_runtime::block_on(self.fetch(app, false)) {
                        Ok(()) => CHECK_EVERY,
                        // Being offline is normal here, so the user is never told.
                        Err(err) => {
                            crate::logger::log("UPDATE", &format!("{err}"));
                            self.set_progress(app, UpdateProgress::default());
                            RETRY_AFTER
                        }
                    };
                    self.checking.store(false, Ordering::SeqCst);
                    next_check = Instant::now() + wait;
                }
            }
            thread::sleep(TICK);
        }
    }

    async fn fetch(&self, app: &AppHandle, manual: bool) -> Result<(), Error> {
        let dir = app.path().app_local_data_dir()?.join("updates");
        let updater = app
            .updater_builder()
            .configure_client(|client| client.connect_timeout(STALLED).read_timeout(STALLED))
            .build()?;
        let Some(update) = updater.check().await? else {
            // Nothing newer: what an earlier update left behind is no longer needed.
            keep_only(&dir, None);
            self.set_progress(
                app,
                UpdateProgress {
                    status: if manual { "up_to_date" } else { "idle" }.to_string(),
                    available_version: None,
                    progress_percent: None,
                    error_message: None,
                },
            );
            return Ok(());
        };
        if self
            .ready
            .lock()
            .as_ref()
            .is_some_and(|r| r.update.version == update.version)
        {
            return Ok(());
        }

        let version = update.version.clone();
        // Kept on disk, so an update that waits for the user is not downloaded again every launch.
        let file = dir.join(format!("{version}.exe"));
        let saved = std::fs::read(&file).is_ok_and(|bytes| update.verify(&bytes).is_ok());
        if !saved {
            self.set_progress(
                app,
                UpdateProgress {
                    status: "downloading".to_string(),
                    available_version: Some(version.clone()),
                    progress_percent: Some(0),
                    error_message: None,
                },
            );

            let mut downloaded: u64 = 0;
            let mut last_pct: u8 = 0;
            let bytes = update
                .download(
                    |chunk_len, content_len| {
                        downloaded = downloaded.saturating_add(chunk_len as u64);
                        if let Some(total) = content_len.filter(|&t| t > 0) {
                            let pct = ((downloaded.saturating_mul(100)) / total).min(100) as u8;
                            if pct >= last_pct.saturating_add(2) || pct == 100 {
                                last_pct = pct;
                                self.set_progress(
                                    app,
                                    UpdateProgress {
                                        status: "downloading".to_string(),
                                        available_version: Some(version.clone()),
                                        progress_percent: Some(pct),
                                        error_message: None,
                                    },
                                );
                            }
                        }
                    },
                    || {},
                )
                .await?;
            std::fs::create_dir_all(&dir)?;
            let part = file.with_extension("part");
            std::fs::write(&part, bytes)?;
            std::fs::rename(&part, &file)?;
        }

        *self.ready.lock() = Some(ReadyUpdate {
            update,
            file: file.clone(),
        });
        keep_only(&dir, Some(&file));
        self.set_progress(
            app,
            UpdateProgress {
                status: "ready".to_string(),
                available_version: Some(version.clone()),
                progress_percent: Some(100),
                error_message: None,
            },
        );
        app.emit("tasbeeh://update-ready", version)?;
        Ok(())
    }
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
        let names = || {
            std::fs::read_dir(&dir)
                .unwrap()
                .map(|e| e.unwrap().file_name())
                .collect::<Vec<_>>()
        };
        keep_only(&dir, Some(&dir.join("2.1.0.exe")));
        assert_eq!(names(), ["2.1.0.exe"]);
        keep_only(&dir, None);
        assert!(names().is_empty());
        std::fs::remove_dir(&dir).unwrap();
    }

    /// Settings saved by an older version have no such field: updating starts on.
    #[test]
    fn auto_update_is_on_unless_turned_off() {
        let read = |json: &str| {
            serde_json::from_str::<crate::domain::AppSettings>(json)
                .unwrap()
                .auto_update
        };
        assert!(read("{}"));
        assert!(!read(r#"{"autoUpdate":false}"#));
    }

    #[test]
    fn unpacked_test_process_is_not_detected_as_msix() {
        assert!(!is_msix_package());
    }
}
