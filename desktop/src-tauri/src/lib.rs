pub mod ai;
pub mod audio;
pub mod commands;
pub mod config;
pub mod domain;
pub mod storage;

use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WindowEvent};

use crate::audio::pipeline::AudioPipeline;
use crate::commands::AppState;
use crate::config::AppPaths;
use crate::domain::{CelebrationPayload, ReminderPayload};
use crate::storage::db::Database;

/// Shows the frameless transparent always-on-top desktop overlay window at the
/// bottom-right corner of the primary Windows monitor — works even when the main
/// window is closed / minimized to tray, without stealing focus from other apps.
pub fn show_overlay_window<T: serde::Serialize>(
    app: &AppHandle,
    event_name: &str,
    payload: &T,
    width: f64,
    height: f64,
) {
    if let Some(win) = app.get_webview_window("overlay") {
        let _ = win.set_size(LogicalSize::new(width, height));
        if let Ok(Some(monitor)) = win.primary_monitor() {
            let scale = monitor.scale_factor();
            let area = monitor.work_area();
            let work_right = (area.position.x as f64 + area.size.width as f64) / scale;
            let work_bottom = (area.position.y as f64 + area.size.height as f64) / scale;
            let x = (work_right - width - 20.0).max(12.0);
            let y = (work_bottom - height - 20.0).max(12.0);
            let _ = win.set_position(LogicalPosition::new(x, y));
        }
        let _ = win.emit(event_name, payload);
        let _ = win.show();
    }
}

pub fn show_reminder_overlay(app: &AppHandle, payload: &ReminderPayload) {
    show_overlay_window(app, "tasbeeh://overlay-reminder", payload, 420.0, 230.0);
}

pub fn show_celebration_overlay(app: &AppHandle, payload: &CelebrationPayload) {
    show_overlay_window(app, "tasbeeh://overlay-celebration", payload, 450.0, 310.0);
}

fn prepend_cuda_path(paths: &AppPaths) {
    let mut new_paths = Vec::new();
    for dir in [&paths.cudart_bin_dir, &paths.sherpa_lib_dir, &paths.cuda_lib_dir] {
        if dir.exists() {
            new_paths.push(dir.clone());
        }
    }
    if !new_paths.is_empty() {
        let cur = std::env::var_os("PATH").unwrap_or_default();
        new_paths.extend(std::env::split_paths(&cur));
        if let Ok(joined) = std::env::join_paths(new_paths) {
            std::env::set_var("PATH", joined);
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let paths = AppPaths::discover();
    prepend_cuda_path(&paths);

    let db = Database::open(&paths.database_path)
        .expect("Failed to open TasbeehPlus SQLite database");

    let db_for_setup = db.clone();
    let paths_for_setup = paths.clone();

    tauri::Builder::default()
        .setup(move |app| {
            let handle = app.handle().clone();
            let pipeline = AudioPipeline::new(paths_for_setup.clone(), db_for_setup.clone(), handle.clone())?;

            // Build native system tray
            let show_item = MenuItem::with_id(app, "show", "إظهار تسبيح بلس", true, None::<&str>)?;
            let toggle_item =
                MenuItem::with_id(app, "toggle", "بدء / إيقاف مؤقت للاستماع", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "خروج نهائي", true, None::<&str>)?;
            let tray_menu = Menu::with_items(app, &[&show_item, &toggle_item, &quit_item])?;

            let pipeline_tray = Arc::clone(&pipeline);
            let _tray = TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("تسبيح بلس")
                .menu(&tray_menu)
                .on_menu_event(move |app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(win) = app.get_webview_window("main") {
                            let _ = win.show();
                            let _ = win.set_focus();
                        }
                    }
                    "toggle" => {
                        let st = pipeline_tray.status();
                        if !st.is_listening {
                            let _ = pipeline_tray.start_listening();
                        } else if st.is_paused {
                            let _ = pipeline_tray.resume_listening();
                        } else {
                            let _ = pipeline_tray.pause_listening();
                        }
                    }
                    "quit" => {
                        pipeline_tray.shutdown();
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        if let Some(win) = tray.app_handle().get_webview_window("main") {
                            let _ = win.show();
                            let _ = win.set_focus();
                        }
                    }
                })
                .build(app)?;

            // Auto-start listening cleanly once models finish loading
            let auto_pipeline = Arc::clone(&pipeline);
            thread::spawn(move || {
                for _ in 0..120 {
                    if auto_pipeline.status().models_ready {
                        let _ = auto_pipeline.start_listening();
                        break;
                    }
                    thread::sleep(Duration::from_millis(250));
                }
            });

            // Periodic gentle Dhikr reminder scheduler
            let rem_db = db_for_setup.clone();
            let rem_app = handle.clone();
            thread::spawn(move || {
                let mut last_tick = Instant::now();
                let mut idx = 0usize;
                loop {
                    thread::sleep(Duration::from_secs(30));
                    let settings = rem_db.get_settings().unwrap_or_default();
                    if !settings.reminders_enabled {
                        last_tick = Instant::now();
                        continue;
                    }
                    let interval_mins: u64 = match settings.reminder_priority {
                        0 => 90,
                        2 => 20,
                        _ => 45,
                    };
                    if last_tick.elapsed() >= Duration::from_secs(interval_mins * 60) {
                        if let Ok(Some(payload)) = rem_db.build_smart_reminder(idx) {
                            idx = idx.wrapping_add(1);
                            show_reminder_overlay(&rem_app, &payload);
                        }
                        last_tick = Instant::now();
                    }
                }
            });

            app.manage(AppState {
                db: db_for_setup,
                pipeline,
            });

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "overlay" {
                    api.prevent_close();
                    let _ = window.hide();
                    return;
                }
                let state = window.state::<AppState>();
                let minimize = state
                    .db
                    .get_settings()
                    .map(|s| s.minimize_to_tray)
                    .unwrap_or(true);
                if minimize {
                    api.prevent_close();
                    let _ = window.hide();
                } else {
                    state.pipeline.shutdown();
                    window.app_handle().exit(0);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_dashboard_snapshot,
            commands::get_pipeline_status,
            commands::get_settings,
            commands::save_settings,
            commands::list_microphones,
            commands::start_listening,
            commands::pause_listening,
            commands::resume_listening,
            commands::stop_listening,
            commands::increment_dhikr_manual,
            commands::create_wird_goal,
            commands::delete_wird_goal,
            commands::enroll_voice_profile,
            commands::clear_voice_profile,
            commands::get_next_reminder,
            commands::get_stats_report,
            commands::preview_reminder_overlay,
            commands::preview_celebration_overlay,
            commands::hide_overlay,
            commands::report_false_positive,
            commands::report_missed_dhikr,
            commands::enroll_dhikr_prototype,
            commands::clear_dhikr_prototype,
        ])
        .run(tauri::generate_context!())
        .expect("error while running TasbeehPlus");
}
