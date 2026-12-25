pub mod ai;
pub mod audio;
pub mod commands;
pub mod config;
pub mod domain;
pub mod hotkey;
pub mod storage;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WindowEvent};

use crate::audio::pipeline::AudioPipeline;
use crate::commands::AppState;
use crate::config::AppPaths;
use crate::domain::{CelebrationPayload, HudSettings, ReminderPayload};
use crate::storage::db::Database;

static HUD_PROGRAMMATIC_MOVE: AtomicBool = AtomicBool::new(false);
static HUD_MOVE_SEQ: AtomicU64 = AtomicU64::new(0);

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

/// Synchronizes the always-on-top translucent Desktop Live HUD window (size, corner/custom
/// position, click-through lock, visibility, and live config event). Works even when the
/// main window is closed / hidden in System Tray.
pub fn sync_hud_window(app: &AppHandle, hud: &HudSettings, active_wird_count: usize) {
    let Some(win) = app.get_webview_window("hud") else {
        return;
    };

    let _ = win.emit("tasbeeh://hud-config", hud);

    if !hud.enabled {
        let _ = win.hide();
        return;
    }

    let scale_mul: f64 = match hud.scale.as_str() {
        "sm" => 0.88,
        "lg" => 1.14,
        _ => 1.0,
    };

    let (base_w, base_h) = if hud.collapsed {
        (286.0, 58.0)
    } else {
        match hud.layout.as_str() {
            "minimal" => (286.0, 62.0),
            "compact" => (388.0, 118.0),
            _ => {
                let wird_rows = if hud.show_wirds { active_wird_count.clamp(1, 5) } else { 0 };
                (340.0, 92.0 + 35.0 * wird_rows as f64)
            }
        }
    };

    let width = (base_w * scale_mul).round();
    let height = (base_h * scale_mul).round();

    HUD_PROGRAMMATIC_MOVE.store(true, Ordering::SeqCst);
    let _ = win.set_size(LogicalSize::new(width, height));

    if let Ok(Some(monitor)) = win.primary_monitor() {
        let scale = monitor.scale_factor();
        let area = monitor.work_area();
        let work_left = area.position.x as f64 / scale;
        let work_top = area.position.y as f64 / scale;
        let work_right = (area.position.x as f64 + area.size.width as f64) / scale;
        let work_bottom = (area.position.y as f64 + area.size.height as f64) / scale;
        let margin = 16.0;

        let (x, y) = match hud.position.as_str() {
            "top-right" => ((work_right - width - margin).max(work_left + 8.0), work_top + margin),
            "bottom-left" => (work_left + margin, (work_bottom - height - margin).max(work_top + 8.0)),
            "bottom-right" => (
                (work_right - width - margin).max(work_left + 8.0),
                (work_bottom - height - margin).max(work_top + 8.0),
            ),
            "custom" => {
                let cx = hud.custom_x.unwrap_or(work_left + margin);
                let cy = hud.custom_y.unwrap_or(work_top + margin);
                (
                    cx.clamp(work_left + 4.0, (work_right - width - 4.0).max(work_left + 4.0)),
                    cy.clamp(work_top + 4.0, (work_bottom - height - 4.0).max(work_top + 4.0)),
                )
            }
            _ => (work_left + margin, work_top + margin), // "top-left" default (avoids bottom-right overlay!)
        };

        let _ = win.set_position(LogicalPosition::new(x, y));
    }

    let _ = win.set_always_on_top(true);
    let _ = win.set_ignore_cursor_events(hud.click_through);
    let _ = win.show();
    let _ = win.set_ignore_cursor_events(hud.click_through);
    HUD_PROGRAMMATIC_MOVE.store(false, Ordering::SeqCst);
}

fn prepend_runtime_path(paths: &AppPaths) {
    if paths.sherpa_lib_dir.exists() {
        let mut new_paths = vec![paths.sherpa_lib_dir.clone()];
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
    prepend_runtime_path(&paths);

    let db = Database::open(&paths.database_path)
        .expect("Failed to open TasbeehPlus SQLite database");

    let db_for_setup = db.clone();
    let paths_for_setup = paths.clone();

    tauri::Builder::default()
        .setup(move |app| {
            let handle = app.handle().clone();
            let pipeline = AudioPipeline::new(paths_for_setup.clone(), db_for_setup.clone(), handle.clone())?;
            let startup_settings = db_for_setup.get_settings().unwrap_or_default();
            let hotkeys = hotkey::HotkeyManager::start(
                handle.clone(),
                startup_settings.hud.toggle_shortcut.clone(),
            );

            // CRITICAL: Register AppState IMMEDIATELY before any WebView2 window or tray callback
            // invokes commands (prevents "state not managed" startup race condition!).
            app.manage(AppState {
                db: db_for_setup.clone(),
                pipeline: Arc::clone(&pipeline),
                hotkeys,
            });

            // Build native system tray
            let show_item = MenuItem::with_id(app, "show", "إظهار تسبيح بلس", true, None::<&str>)?;
            let toggle_hud_item = MenuItem::with_id(
                app,
                "toggle_hud",
                "إظهار / إخفاء الشاشة العائمة (HUD)",
                true,
                None::<&str>,
            )?;
            let toggle_hud_lock_item = MenuItem::with_id(
                app,
                "toggle_hud_lock",
                "قفل / فتح تحريك الشاشة العائمة",
                true,
                None::<&str>,
            )?;
            let toggle_item =
                MenuItem::with_id(app, "toggle", "بدء / إيقاف مؤقت للاستماع", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "خروج نهائي", true, None::<&str>)?;
            let tray_menu = Menu::with_items(
                app,
                &[
                    &show_item,
                    &toggle_hud_item,
                    &toggle_hud_lock_item,
                    &toggle_item,
                    &quit_item,
                ],
            )?;

            let pipeline_tray = Arc::clone(&pipeline);
            let db_tray = db_for_setup.clone();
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
                    "toggle_hud" => {
                        let mut settings = db_tray.get_settings().unwrap_or_default();
                        settings.hud.enabled = !settings.hud.enabled;
                        let _ = db_tray.save_settings(&settings);
                        pipeline_tray.set_hud_settings(settings.hud.clone());
                        let wird_count = db_tray
                            .get_active_wird_dhikrs()
                            .map(|w| w.len())
                            .unwrap_or(0);
                        sync_hud_window(app, &settings.hud, wird_count);
                        let _ = app.emit("tasbeeh://settings-updated", &settings);
                    }
                    "toggle_hud_lock" => {
                        let mut settings = db_tray.get_settings().unwrap_or_default();
                        if !settings.hud.click_through {
                            // Locking: capture current window coordinates if user dragged it
                            if let Some(win) = app.get_webview_window("hud") {
                                if let (Ok(pos), Ok(Some(mon))) =
                                    (win.outer_position(), win.primary_monitor())
                                {
                                    let scale = mon.scale_factor();
                                    settings.hud.position = "custom".to_string();
                                    settings.hud.custom_x = Some(pos.x as f64 / scale);
                                    settings.hud.custom_y = Some(pos.y as f64 / scale);
                                }
                            }
                            settings.hud.click_through = true;
                        } else {
                            settings.hud.enabled = true;
                            settings.hud.click_through = false;
                        }
                        let _ = db_tray.save_settings(&settings);
                        pipeline_tray.set_hud_settings(settings.hud.clone());
                        let wird_count = db_tray
                            .get_active_wird_dhikrs()
                            .map(|w| w.len())
                            .unwrap_or(0);
                        sync_hud_window(app, &settings.hud, wird_count);
                        let _ = app.emit("tasbeeh://settings-updated", &settings);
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
                    if let Err(err) = rem_db.backup_daily() {
                        eprintln!("[DB] daily backup failed: {err}");
                    }
                    let hour = chrono::Timelike::hour(&chrono::Local::now());
                    if !settings.reminders_enabled || settings.is_quiet_at(hour) {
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

            // Synchronize always-on-top Live Desktop HUD immediately on startup
            let startup_settings = db_for_setup.get_settings().unwrap_or_default();
            let startup_wirds = db_for_setup
                .get_active_wird_dhikrs()
                .map(|w| w.len())
                .unwrap_or(0);
            sync_hud_window(&handle, &startup_settings.hud, startup_wirds);

            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::Moved(pos) if window.label() == "hud" => {
                if HUD_PROGRAMMATIC_MOVE.load(Ordering::SeqCst) {
                    return;
                }
                let seq = HUD_MOVE_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
                let app_handle = window.app_handle().clone();
                let px = pos.x;
                let py = pos.y;
                thread::spawn(move || {
                    thread::sleep(Duration::from_millis(450));
                    if HUD_MOVE_SEQ.load(Ordering::SeqCst) != seq {
                        return;
                    }
                    let Some(hud_win) = app_handle.get_webview_window("hud") else {
                        return;
                    };
                    let scale = hud_win
                        .primary_monitor()
                        .ok()
                        .flatten()
                        .map(|m| m.scale_factor())
                        .unwrap_or(1.0);
                    let lx = (px as f64 / scale).round();
                    let ly = (py as f64 / scale).round();
                    let Some(state) = app_handle.try_state::<AppState>() else {
                        return;
                    };
                    if let Ok(mut settings) = state.db.get_settings() {
                        settings.hud.position = "custom".to_string();
                        settings.hud.custom_x = Some(lx);
                        settings.hud.custom_y = Some(ly);
                        let _ = state.db.save_settings(&settings);
                        state.pipeline.set_hud_settings(settings.hud.clone());
                        let _ = app_handle.emit("tasbeeh://settings-updated", &settings);
                        let _ = app_handle.emit("tasbeeh://hud-config", &settings.hud);
                    }
                });
            }
            WindowEvent::CloseRequested { api, .. } => {
                if window.label() == "overlay" || window.label() == "hud" {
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
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_dashboard_snapshot,
            commands::get_pipeline_status,
            commands::get_settings,
            commands::save_settings,
            commands::update_hud_settings,
            commands::toggle_hud,
            commands::toggle_hud_collapse,
            commands::flip_hud_side,
            commands::lock_hud_current_position,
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
            commands::restore_wird_goal,
            commands::undo_last_count,
            commands::export_counts,
        ])
        .run(tauri::generate_context!())
        .expect("error while running TasbeehPlus");
}
