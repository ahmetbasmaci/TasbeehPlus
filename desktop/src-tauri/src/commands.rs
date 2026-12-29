use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager, State};

use crate::audio::pipeline::AudioPipeline;
use crate::domain::{
    AppSettings, AudioDeviceInfo, CelebrationPayload, DashboardSnapshot, FeedbackReportResult,
    HabitsReport, HudSettings, PipelineStatus, ReminderPayload, StatsReport, UndoResult,
};
use crate::hotkey::HotkeyManager;
use crate::storage::db::Database;
use crate::updates::{UpdateState, Updates};

static REMINDER_PREVIEW_COUNTER: AtomicUsize = AtomicUsize::new(0);

pub struct AppState {
    pub db: Database,
    pub pipeline: Arc<AudioPipeline>,
    pub hotkeys: Arc<HotkeyManager>,
    pub updates: Arc<Updates>,
}

fn emit_snapshot_and_sync_hud(app: &AppHandle, db: &Database, snapshot: &DashboardSnapshot) {
    let _ = app.emit("tasbeeh://snapshot-updated", snapshot);
    if let Ok(settings) = db.get_settings() {
        crate::sync_hud_window(app, &settings.hud, snapshot.wirds.len());
    }
}

#[tauri::command]
pub fn get_dashboard_snapshot(state: State<'_, AppState>) -> Result<DashboardSnapshot, String> {
    state.db.get_dashboard_snapshot().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_pipeline_status(state: State<'_, AppState>) -> PipelineStatus {
    state.pipeline.status()
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    state.db.get_settings().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_settings(
    settings: AppSettings,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PipelineStatus, String> {
    let prev = state.db.get_settings().unwrap_or_default();
    if prev.launch_on_startup != settings.launch_on_startup {
        crate::autostart::sync(settings.launch_on_startup)?;
    }
    state.hotkeys.apply(&prev.hud, &settings.hud)?;
    let hud_clone = settings.hud.clone();
    let settings_clone = settings.clone();
    let st = state
        .pipeline
        .apply_settings(settings)
        .map_err(|e| e.to_string())?;
    let wird_count = state
        .db
        .get_active_wird_dhikrs()
        .map(|w| w.len())
        .unwrap_or(0);
    crate::sync_hud_window(&app, &hud_clone, wird_count);
    let _ = app.emit("tasbeeh://settings-updated", &settings_clone);
    Ok(st)
}

#[tauri::command]
pub fn update_hud_settings(
    mut hud: HudSettings,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppSettings, String> {
    hud.opacity = hud.opacity.clamp(0.25, 1.0);
    let mut settings = state.db.get_settings().map_err(|e| e.to_string())?;
    state.hotkeys.apply(&settings.hud, &hud)?;
    settings.hud = hud.clone();
    state
        .db
        .save_settings(&settings)
        .map_err(|e| e.to_string())?;
    state.pipeline.set_hud_settings(hud.clone());
    let wird_count = state
        .db
        .get_active_wird_dhikrs()
        .map(|w| w.len())
        .unwrap_or(0);
    crate::sync_hud_window(&app, &hud, wird_count);
    let _ = app.emit("tasbeeh://settings-updated", &settings);
    Ok(settings)
}

#[tauri::command]
pub fn toggle_hud(app: AppHandle, state: State<'_, AppState>) -> Result<AppSettings, String> {
    let mut settings = state.db.get_settings().map_err(|e| e.to_string())?;
    settings.hud.enabled = !settings.hud.enabled;
    state
        .db
        .save_settings(&settings)
        .map_err(|e| e.to_string())?;
    state.pipeline.set_hud_settings(settings.hud.clone());
    let wird_count = state
        .db
        .get_active_wird_dhikrs()
        .map(|w| w.len())
        .unwrap_or(0);
    crate::sync_hud_window(&app, &settings.hud, wird_count);
    let _ = app.emit("tasbeeh://settings-updated", &settings);
    Ok(settings)
}

#[tauri::command]
pub fn toggle_hud_collapse(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppSettings, String> {
    let mut settings = state.db.get_settings().map_err(|e| e.to_string())?;
    settings.hud.collapsed = !settings.hud.collapsed;
    state
        .db
        .save_settings(&settings)
        .map_err(|e| e.to_string())?;
    state.pipeline.set_hud_settings(settings.hud.clone());
    let wird_count = state
        .db
        .get_active_wird_dhikrs()
        .map(|w| w.len())
        .unwrap_or(0);
    crate::sync_hud_window(&app, &settings.hud, wird_count);
    let _ = app.emit("tasbeeh://settings-updated", &settings);
    Ok(settings)
}

#[tauri::command]
pub fn flip_hud_side(app: AppHandle, state: State<'_, AppState>) -> Result<AppSettings, String> {
    let mut settings = state.db.get_settings().map_err(|e| e.to_string())?;
    match settings.hud.position.as_str() {
        "top-left" => settings.hud.position = "top-right".to_string(),
        "top-right" => settings.hud.position = "top-left".to_string(),
        "bottom-left" => settings.hud.position = "bottom-right".to_string(),
        "bottom-right" => settings.hud.position = "bottom-left".to_string(),
        _ => {
            if let Some(win) = app.get_webview_window("hud") {
                if let (Ok(pos), Ok(size), Ok(Some(mon))) =
                    (win.outer_position(), win.outer_size(), win.primary_monitor())
                {
                    let scale = mon.scale_factor();
                    let area = mon.work_area();
                    let work_left = area.position.x as f64 / scale;
                    let work_right = (area.position.x as f64 + area.size.width as f64) / scale;
                    let mid_x = (work_left + work_right) / 2.0;
                    let cur_x = pos.x as f64 / scale;
                    let cur_y = pos.y as f64 / scale;
                    let win_w = size.width as f64 / scale;
                    let margin = 16.0;
                    let next_x = if cur_x + win_w / 2.0 < mid_x {
                        (work_right - win_w - margin).max(work_left + 8.0)
                    } else {
                        work_left + margin
                    };
                    settings.hud.position = "custom".to_string();
                    settings.hud.custom_x = Some(next_x);
                    settings.hud.custom_y = Some(cur_y);
                } else {
                    settings.hud.position = "top-right".to_string();
                }
            } else {
                settings.hud.position = "top-right".to_string();
            }
        }
    }
    state
        .db
        .save_settings(&settings)
        .map_err(|e| e.to_string())?;
    state.pipeline.set_hud_settings(settings.hud.clone());
    let wird_count = state
        .db
        .get_active_wird_dhikrs()
        .map(|w| w.len())
        .unwrap_or(0);
    crate::sync_hud_window(&app, &settings.hud, wird_count);
    let _ = app.emit("tasbeeh://settings-updated", &settings);
    Ok(settings)
}

#[tauri::command]
pub fn lock_hud_current_position(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppSettings, String> {
    let mut settings = state.db.get_settings().map_err(|e| e.to_string())?;
    crate::hotkey::keep_current_position(&app, &mut settings.hud);
    settings.hud.click_through = true;
    state
        .db
        .save_settings(&settings)
        .map_err(|e| e.to_string())?;
    state.pipeline.set_hud_settings(settings.hud.clone());
    let wird_count = state
        .db
        .get_active_wird_dhikrs()
        .map(|w| w.len())
        .unwrap_or(0);
    crate::sync_hud_window(&app, &settings.hud, wird_count);
    let _ = app.emit("tasbeeh://settings-updated", &settings);
    Ok(settings)
}

#[tauri::command]
pub fn list_microphones(state: State<'_, AppState>) -> Vec<AudioDeviceInfo> {
    state.pipeline.list_microphones()
}

#[tauri::command]
pub fn start_listening(app: AppHandle, state: State<'_, AppState>) -> Result<PipelineStatus, String> {
    let prev = state.pipeline.status();
    let was_live = prev.is_listening && !prev.is_paused;
    let st = state.pipeline.start_listening().map_err(|e| e.to_string())?;
    if !was_live && st.is_listening && !st.is_paused {
        crate::play_sound_if_enabled(&app, crate::sound::SoundEffect::MicOn);
    }
    Ok(st)
}

#[tauri::command]
pub fn pause_listening(app: AppHandle, state: State<'_, AppState>) -> PipelineStatus {
    let prev = state.pipeline.status();
    let was_live = prev.is_listening && !prev.is_paused;
    let st = state.pipeline.pause_listening();
    if was_live && st.is_paused {
        crate::play_sound_if_enabled(&app, crate::sound::SoundEffect::MicOff);
    }
    st
}

#[tauri::command]
pub fn resume_listening(app: AppHandle, state: State<'_, AppState>) -> PipelineStatus {
    let prev = state.pipeline.status();
    let was_live = prev.is_listening && !prev.is_paused;
    let st = state.pipeline.resume_listening();
    if !was_live && st.is_listening && !st.is_paused {
        crate::play_sound_if_enabled(&app, crate::sound::SoundEffect::MicOn);
    }
    st
}

#[tauri::command]
pub fn stop_listening(app: AppHandle, state: State<'_, AppState>) -> PipelineStatus {
    let prev = state.pipeline.status();
    let was_live = prev.is_listening && !prev.is_paused;
    let st = state.pipeline.stop_listening();
    if was_live {
        crate::play_sound_if_enabled(&app, crate::sound::SoundEffect::MicOff);
    }
    st
}

#[tauri::command]
pub fn increment_dhikr_manual(
    dhikr_id: i64,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<DashboardSnapshot, String> {
    let settings = state.db.get_settings().unwrap_or_default();
    if let Ok(Some(cel)) = state
        .db
        .record_tasbeeh(dhikr_id, 1, 0, "", 1.0, settings.celebrations_enabled)
    {
        crate::show_celebration_overlay(&app, &cel);
    }
    let snap = state.db.get_dashboard_snapshot().map_err(|e| e.to_string())?;
    let _ = app.emit("tasbeeh://snapshot-updated", &snap);
    Ok(snap)
}

#[tauri::command]
pub fn create_wird_goal(
    phrase: String,
    daily_target: i64,
    target_days: i64,
    celebration_enabled: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<DashboardSnapshot, String> {
    state
        .db
        .create_wird_goal(&phrase, daily_target, target_days, celebration_enabled)
        .map_err(|e| e.to_string())?;
    state.pipeline.refresh_dhikrs();
    let snap = state.db.get_dashboard_snapshot().map_err(|e| e.to_string())?;
    emit_snapshot_and_sync_hud(&app, &state.db, &snap);
    Ok(snap)
}

#[tauri::command]
pub fn delete_wird_goal(
    goal_id: i64,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<DashboardSnapshot, String> {
    state
        .db
        .delete_wird_goal(goal_id)
        .map_err(|e| e.to_string())?;
    state.pipeline.refresh_dhikrs();
    let snap = state.db.get_dashboard_snapshot().map_err(|e| e.to_string())?;
    emit_snapshot_and_sync_hud(&app, &state.db, &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn enroll_voice_profile(
    duration_secs: u64,
    mode: Option<String>,
    state: State<'_, AppState>,
) -> Result<PipelineStatus, String> {
    let pipeline = Arc::clone(&state.pipeline);
    let append_condition = mode.as_deref() == Some("whisper");
    tauri::async_runtime::spawn_blocking(move || {
        pipeline.enroll_voice_profile(duration_secs, append_condition)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn clear_voice_profile(state: State<'_, AppState>) -> Result<PipelineStatus, String> {
    state
        .pipeline
        .clear_voice_profile()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_next_reminder(state: State<'_, AppState>) -> Result<Option<ReminderPayload>, String> {
    let idx = REMINDER_PREVIEW_COUNTER.fetch_add(1, Ordering::Relaxed);
    state
        .db
        .build_smart_reminder(idx)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_stats_report(
    period: String,
    start_date: Option<String>,
    end_date: Option<String>,
    state: State<'_, AppState>,
) -> Result<StatsReport, String> {
    state
        .db
        .get_stats_report(&period, start_date.as_deref(), end_date.as_deref())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn preview_reminder_overlay(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let idx = REMINDER_PREVIEW_COUNTER.fetch_add(1, Ordering::Relaxed);
    if let Some(payload) = state.db.build_smart_reminder(idx).map_err(|e| e.to_string())? {
        crate::show_reminder_overlay(&app, &payload);
    }
    Ok(())
}

#[tauri::command]
pub fn preview_celebration_overlay(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let snap = state.db.get_dashboard_snapshot().map_err(|e| e.to_string())?;
    let first = snap.wirds.first();
    let payload = CelebrationPayload {
        dhikr_name: first
            .map(|w| w.dhikr_name.clone())
            .unwrap_or_else(|| "أستغفر الله وأتوب إليه".to_string()),
        daily_target: first.map(|w| w.daily_target).unwrap_or(100),
        all_wirds_completed: !snap.wirds.is_empty()
            && snap.wirds.iter().all(|w| w.is_completed_today),
    };
    crate::show_celebration_overlay(&app, &payload);
    Ok(())
}

#[tauri::command]
pub fn hide_overlay(app: AppHandle) {
    if let Some(win) = app.get_webview_window("overlay") {
        let _ = win.hide();
    }
}

#[tauri::command]
pub fn report_false_positive(
    clip_id: u64,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<FeedbackReportResult, String> {
    let res = state
        .pipeline
        .report_false_positive(clip_id)
        .map_err(|e| e.to_string())?;
    let _ = app.emit("tasbeeh://snapshot-updated", &res.snapshot);
    Ok(res)
}

#[tauri::command]
pub fn report_missed_dhikr(
    clip_id: u64,
    dhikr_id: i64,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<FeedbackReportResult, String> {
    let res = state
        .pipeline
        .report_missed_dhikr(clip_id, dhikr_id, &app)
        .map_err(|e| e.to_string())?;
    let _ = app.emit("tasbeeh://snapshot-updated", &res.snapshot);
    Ok(res)
}

#[tauri::command]
pub fn get_habits_report(state: State<'_, AppState>) -> Result<HabitsReport, String> {
    state.db.get_habits_report().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_update_state(app: AppHandle, state: State<'_, AppState>) -> UpdateState {
    state.updates.state(&app)
}

#[tauri::command]
pub fn check_for_updates(app: AppHandle, state: State<'_, AppState>) -> UpdateState {
    state.updates.check_now(app)
}

/// Async, so the window stays alive while the file is read and checked.
#[tauri::command]
pub async fn install_update(state: State<'_, AppState>) -> Result<(), String> {
    state.updates.install().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn export_backup(state: State<'_, AppState>) -> Result<Option<String>, String> {
    let db = state.db.clone();
    let default_name = format!(
        "TasbeehPlus-backup-{}.db",
        chrono::Local::now().format("%Y-%m-%d")
    );
    tauri::async_runtime::spawn_blocking(move || {
        let Some(dest) = crate::file_dialog::pick_save_db_path(&default_name) else {
            return Ok(None);
        };
        db.export_backup(&dest).map_err(|e| e.to_string())?;
        Ok(Some(dest.to_string_lossy().into_owned()))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn import_backup(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<DashboardSnapshot>, String> {
    let db = state.db.clone();
    let prev_settings = db.get_settings().unwrap_or_default();
    let selected = tauri::async_runtime::spawn_blocking(crate::file_dialog::pick_open_db_path)
        .await
        .map_err(|e| e.to_string())?;
    let Some(src) = selected else {
        return Ok(None);
    };

    let restore_db = db.clone();
    tauri::async_runtime::spawn_blocking(move || restore_db.import_backup(&src))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;

    let next_settings = db.get_settings().map_err(|e| e.to_string())?;
    let _ = crate::autostart::sync(next_settings.launch_on_startup);
    let _ = state.hotkeys.apply(&prev_settings.hud, &next_settings.hud);
    state.pipeline.reload_from_db();

    let snap = db.get_dashboard_snapshot().map_err(|e| e.to_string())?;
    crate::sync_hud_window(&app, &next_settings.hud, snap.wirds.len());
    let _ = app.emit("tasbeeh://settings-updated", &next_settings);
    let _ = app.emit("tasbeeh://snapshot-updated", &snap);
    Ok(Some(snap))
}

#[tauri::command]
pub fn restore_default_wirds(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<DashboardSnapshot, String> {
    state
        .db
        .restore_default_wirds()
        .map_err(|e| e.to_string())?;
    state.pipeline.refresh_dhikrs();
    let snap = state.db.get_dashboard_snapshot().map_err(|e| e.to_string())?;
    emit_snapshot_and_sync_hud(&app, &state.db, &snap);
    Ok(snap)
}

#[tauri::command]
pub fn open_logs_folder() -> Result<(), String> {
    let dir = crate::logger::log_dir().ok_or_else(|| "مجلد السجلات غير مهيأ بعد.".to_string())?;
    crate::file_dialog::open_folder(&dir)
}

#[tauri::command]
pub fn open_issue_page(app: AppHandle) -> Result<(), String> {
    let version = app.package_info().version.to_string();
    let url = format!(
        "https://github.com/ahmetbasmaci/TasbeehPlus/issues/new?title=%5Bv{version}%5D+"
    );
    crate::file_dialog::open_github_url(&url)
}

#[tauri::command]
pub fn show_main_window(app: AppHandle) {
    crate::show_main_window(&app);
}

#[tauri::command]
pub fn restore_wird_goal(
    goal_id: i64,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<DashboardSnapshot, String> {
    state.db.restore_wird_goal(goal_id).map_err(|e| e.to_string())?;
    state.pipeline.refresh_dhikrs();
    let snap = state.db.get_dashboard_snapshot().map_err(|e| e.to_string())?;
    emit_snapshot_and_sync_hud(&app, &state.db, &snap);
    Ok(snap)
}

#[tauri::command]
pub fn undo_last_count(dhikr_id: Option<i64>, app: AppHandle, state: State<'_, AppState>) -> Result<UndoResult, String> {
    let undone = state.db.undo_last_count(dhikr_id).map_err(|e| e.to_string())?;
    let _ = app.emit("tasbeeh://snapshot-updated", &undone.snapshot);
    Ok(undone)
}
