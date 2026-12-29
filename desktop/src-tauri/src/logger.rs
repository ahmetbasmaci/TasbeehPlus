//! Lightweight rotating file logger (`app.log` / `app.prev.log`) and panic hook
//! so diagnostics survive in Windows GUI builds where stderr has no console.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use chrono::Local;
use parking_lot::Mutex;

const LOG_FILE_NAME: &str = "app.log";
const PREV_LOG_FILE_NAME: &str = "app.prev.log";
const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;

static LOG_DIR: OnceLock<Mutex<PathBuf>> = OnceLock::new();

pub fn init(log_dir: PathBuf) {
    let _ = fs::create_dir_all(&log_dir);
    let _ = LOG_DIR.set(Mutex::new(log_dir));

    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".to_string());
        let payload = info
            .payload()
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| info.payload().downcast_ref::<String>().map(String::as_str))
            .unwrap_or("non-string panic payload");
        log("PANIC", &format!("{payload} at {location}"));
        prev_hook(info);
    }));
}

pub fn log_dir() -> Option<PathBuf> {
    LOG_DIR.get().map(|m| m.lock().clone())
}

pub fn log(tag: &str, msg: &str) {
    #[cfg(debug_assertions)]
    eprintln!("[{tag}] {msg}");

    let Some(lock) = LOG_DIR.get() else {
        return;
    };
    let dir = lock.lock();
    let _ = append_line_with_rotation(&dir, tag, msg, MAX_LOG_BYTES);
}

fn append_line_with_rotation(dir: &Path, tag: &str, msg: &str, max_bytes: u64) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let log_path = dir.join(LOG_FILE_NAME);
    let prev_path = dir.join(PREV_LOG_FILE_NAME);

    if let Ok(meta) = fs::metadata(&log_path) {
        if meta.len() >= max_bytes {
            let _ = fs::remove_file(&prev_path);
            let _ = fs::rename(&log_path, &prev_path);
        }
    }

    let stamp = Local::now().format("%Y-%m-%d %H:%M:%S");
    let mut file = OpenOptions::new().create(true).append(true).open(&log_path)?;
    writeln!(file, "[{stamp}] [{tag}] {msg}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_timestamped_lines_and_rotates_when_full() {
        let dir = std::env::temp_dir().join(format!("tasbeehplus-log-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);

        append_line_with_rotation(&dir, "APP", "first message", 80).unwrap();
        let first = fs::read_to_string(dir.join(LOG_FILE_NAME)).unwrap();
        assert!(first.contains("[APP] first message"));

        append_line_with_rotation(&dir, "APP", &"x".repeat(120), 80).unwrap();
        append_line_with_rotation(&dir, "APP", "after rotate", 80).unwrap();

        assert!(dir.join(PREV_LOG_FILE_NAME).exists());
        let current = fs::read_to_string(dir.join(LOG_FILE_NAME)).unwrap();
        assert!(current.contains("[APP] after rotate"));

        let _ = fs::remove_dir_all(&dir);
    }
}
