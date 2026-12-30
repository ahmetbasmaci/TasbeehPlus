use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager, State};

use crate::audio::pipeline::AudioPipeline;
use crate::domain::queues::{ActiveQueueSession, QueueTemplate};
use crate::domain::{
    AppSettings, AudioDeviceInfo, CelebrationPayload, DashboardSnapshot, FeedbackReportResult,
    FeedbackStorageInfo, HabitsReport, HudSettings, PipelineStatus, ReminderPayload, StatsReport,
    SyncBundle, UndoResult,
};
use crate::hotkey::HotkeyManager;
use crate::storage::db::Database;
use crate::updates::{UpdateState, Updates};
use crate::OverlayItem;

static REMINDER_PREVIEW_COUNTER: AtomicUsize = AtomicUsize::new(0);

pub struct AppState {
    pub db: Database,
    pub pipeline: Arc<AudioPipeline>,
    pub hotkeys: Arc<HotkeyManager>,
    pub updates: Arc<Updates>,
}

fn enrich_snapshot(state: &AppState, mut snapshot: DashboardSnapshot) -> DashboardSnapshot {
    snapshot.active_queue = state.pipeline.active_queue();
    snapshot
}

fn emit_snapshot_and_sync_hud(app: &AppHandle, state: &AppState, snapshot: &DashboardSnapshot) {
    let _ = app.emit("tasbeeh://snapshot-updated", snapshot);
    if let Ok(settings) = state.db.get_settings() {
        crate::sync_hud_window(app, &settings.hud, snapshot.wirds.len());
    }
}

#[tauri::command]
pub fn get_dashboard_snapshot(state: State<'_, AppState>) -> Result<DashboardSnapshot, String> {
    let snap = state.db.get_dashboard_snapshot().map_err(|e| e.to_string())?;
    Ok(enrich_snapshot(&state, snap))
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
    mut settings: AppSettings,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PipelineStatus, String> {
    settings.sanitize();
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
    if let Some(main_win) = app.get_webview_window("main") {
        crate::vibrancy::apply_main_window_chrome(&main_win, settings_clone.theme != "light");
    }
    let _ = app.emit("tasbeeh://settings-updated", &settings_clone);
    Ok(st)
}

#[tauri::command]
pub fn update_hud_settings(
    mut hud: HudSettings,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppSettings, String> {
    hud.clamp_opacity();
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
                let monitor = win
                    .current_monitor()
                    .ok()
                    .flatten()
                    .or_else(|| win.primary_monitor().ok().flatten());
                if let (Ok(pos), Ok(size), Some(mon)) =
                    (win.outer_position(), win.outer_size(), monitor)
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
                    settings.hud.monitor_name = mon.name().cloned();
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
pub fn unlock_hud_position(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppSettings, String> {
    let mut settings = state.db.get_settings().map_err(|e| e.to_string())?;
    settings.hud.click_through = false;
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
    let st = state.pipeline.start_listening().map_err(|e| e.to_string())?;
    if !prev.is_listening && st.is_listening {
        crate::play_sound_if_enabled(&app, crate::sound::SoundEffect::MicOn);
    }
    Ok(st)
}

#[tauri::command]
pub fn pause_listening(app: AppHandle, state: State<'_, AppState>) -> PipelineStatus {
    let prev = state.pipeline.status();
    let st = state.pipeline.stop_listening();
    if prev.is_listening {
        crate::play_sound_if_enabled(&app, crate::sound::SoundEffect::MicOff);
    }
    st
}

#[tauri::command]
pub fn resume_listening(app: AppHandle, state: State<'_, AppState>) -> PipelineStatus {
    let prev = state.pipeline.status();
    let st = state.pipeline.resume_listening();
    if !prev.is_listening && st.is_listening {
        crate::play_sound_if_enabled(&app, crate::sound::SoundEffect::MicOn);
    }
    st
}

#[tauri::command]
pub fn stop_listening(app: AppHandle, state: State<'_, AppState>) -> PipelineStatus {
    let prev = state.pipeline.status();
    let st = state.pipeline.stop_listening();
    if prev.is_listening {
        crate::play_sound_if_enabled(&app, crate::sound::SoundEffect::MicOff);
    }
    st
}

#[tauri::command]
pub fn snooze_listening(minutes: u32, app: AppHandle, state: State<'_, AppState>) -> PipelineStatus {
    let st = state.pipeline.snooze_listening(minutes);
    crate::play_sound_if_enabled(&app, crate::sound::SoundEffect::MicOff);
    st
}

#[tauri::command]
pub fn cancel_snooze(app: AppHandle, state: State<'_, AppState>) -> Result<PipelineStatus, String> {
    let st = state.pipeline.cancel_snooze().map_err(|e| e.to_string())?;
    crate::play_sound_if_enabled(&app, crate::sound::SoundEffect::MicOn);
    Ok(st)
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
    let (step_done, queue_done, next_q) = state.pipeline.advance_queue_hit(dhikr_id, 1);
    if queue_done {
        if let Some(q) = next_q {
            crate::show_celebration_overlay(
                &app,
                &CelebrationPayload {
                    dhikr_name: q.title,
                    daily_target: q.steps.iter().map(|s| s.target).sum(),
                    all_wirds_completed: false,
                },
            );
        }
    } else if step_done {
        crate::play_sound_if_enabled(&app, crate::sound::SoundEffect::StepComplete);
    }
    let snap = enrich_snapshot(
        &state,
        state.db.get_dashboard_snapshot().map_err(|e| e.to_string())?,
    );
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
    let clamped_target = daily_target.clamp(1, 100_000);
    state
        .db
        .create_wird_goal(&phrase, clamped_target, target_days.max(0), celebration_enabled)
        .map_err(|e| e.to_string())?;
    state.pipeline.refresh_dhikrs();
    let snap = enrich_snapshot(
        &state,
        state.db.get_dashboard_snapshot().map_err(|e| e.to_string())?,
    );
    emit_snapshot_and_sync_hud(&app, &state, &snap);
    Ok(snap)
}

#[tauri::command]
pub fn renew_wird_goal(
    goal_id: i64,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<DashboardSnapshot, String> {
    state
        .db
        .renew_wird_goal(goal_id)
        .map_err(|e| e.to_string())?;
    let snap = enrich_snapshot(
        &state,
        state.db.get_dashboard_snapshot().map_err(|e| e.to_string())?,
    );
    emit_snapshot_and_sync_hud(&app, &state, &snap);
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
    let snap = enrich_snapshot(
        &state,
        state.db.get_dashboard_snapshot().map_err(|e| e.to_string())?,
    );
    emit_snapshot_and_sync_hud(&app, &state, &snap);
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
pub fn get_pending_overlay() -> Option<OverlayItem> {
    crate::pending_overlay_item()
}

#[tauri::command]
pub fn hide_overlay(app: AppHandle) {
    crate::dismiss_current_overlay(&app);
}

#[tauri::command]
pub fn report_false_positive(
    clip_id: u64,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<FeedbackReportResult, String> {
    let mut res = state
        .pipeline
        .report_false_positive(clip_id)
        .map_err(|e| e.to_string())?;
    res.snapshot = enrich_snapshot(&state, res.snapshot);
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
    let mut res = state
        .pipeline
        .report_missed_dhikr(clip_id, dhikr_id, &app)
        .map_err(|e| e.to_string())?;
    res.snapshot = enrich_snapshot(&state, res.snapshot);
    let _ = app.emit("tasbeeh://snapshot-updated", &res.snapshot);
    Ok(res)
}

#[tauri::command]
pub fn get_feedback_storage_info(state: State<'_, AppState>) -> FeedbackStorageInfo {
    state.pipeline.feedback_storage_info()
}

#[tauri::command]
pub fn clear_feedback_clips(state: State<'_, AppState>) -> Result<FeedbackStorageInfo, String> {
    state.pipeline.clear_feedback_clips().map_err(|e| e.to_string())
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

    // Stop listening before replacing the live DB so no concurrent insert uses stale dhikr IDs.
    let was_listening = state.pipeline.is_listening();
    if was_listening {
        state.pipeline.stop_listening();
    }

    let restore_db = db.clone();
    let import_res = tauri::async_runtime::spawn_blocking(move || restore_db.import_backup(&src))
        .await
        .map_err(|e| e.to_string())?;

    if let Err(err) = import_res {
        if was_listening {
            let _ = state.pipeline.start_listening();
        }
        return Err(err.to_string());
    }

    let mut next_settings = db.get_settings().map_err(|e| e.to_string())?;
    next_settings.sanitize();
    crate::hotkey::sanitize_shortcuts(&mut next_settings.hud);
    let _ = crate::autostart::sync(next_settings.launch_on_startup);
    let _ = state.hotkeys.apply(&prev_settings.hud, &next_settings.hud);
    state.pipeline.reload_from_db();
    if was_listening {
        let _ = state.pipeline.start_listening();
    }

    let snap = enrich_snapshot(
        &state,
        db.get_dashboard_snapshot().map_err(|e| e.to_string())?,
    );
    crate::sync_hud_window(&app, &next_settings.hud, snap.wirds.len());
    if let Some(main_win) = app.get_webview_window("main") {
        crate::vibrancy::apply_main_window_chrome(&main_win, next_settings.theme != "light");
    }
    let _ = app.emit("tasbeeh://settings-updated", &next_settings);
    let _ = app.emit("tasbeeh://snapshot-updated", &snap);
    Ok(Some(snap))
}

#[tauri::command]
pub async fn export_sync_bundle(state: State<'_, AppState>) -> Result<Option<String>, String> {
    let db = state.db.clone();
    let default_name = format!(
        "TasbeehPlus-sync-{}.json",
        chrono::Local::now().format("%Y-%m-%d")
    );
    tauri::async_runtime::spawn_blocking(move || {
        let Some(dest) = crate::file_dialog::pick_save_json_path(&default_name) else {
            return Ok(None);
        };
        let bundle = db.export_sync_bundle().map_err(|e| e.to_string())?;
        let json = serde_json::to_string_pretty(&bundle).map_err(|e| e.to_string())?;
        std::fs::write(&dest, json).map_err(|e| e.to_string())?;
        Ok(Some(dest.to_string_lossy().into_owned()))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn import_sync_bundle(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<usize>, String> {
    let db = state.db.clone();
    let selected = tauri::async_runtime::spawn_blocking(crate::file_dialog::pick_open_json_path)
        .await
        .map_err(|e| e.to_string())?;
    let Some(src) = selected else {
        return Ok(None);
    };
    let merged = tauri::async_runtime::spawn_blocking(move || {
        let raw = std::fs::read_to_string(&src).map_err(|e| e.to_string())?;
        let bundle: SyncBundle = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        db.import_sync_bundle(&bundle).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;

    let snap = enrich_snapshot(
        &state,
        state.db.get_dashboard_snapshot().map_err(|e| e.to_string())?,
    );
    emit_snapshot_and_sync_hud(&app, &state, &snap);
    Ok(Some(merged))
}

#[tauri::command]
pub async fn save_png_card(bytes: Vec<u8>) -> Result<Option<String>, String> {
    if bytes.len() > 20 * 1024 * 1024 {
        return Err("حجم الصورة كبير جداً.".to_string());
    }
    let default_name = format!("TasbeehPlus-impact-{}.png", chrono::Local::now().format("%Y-%m-%d"));
    tauri::async_runtime::spawn_blocking(move || {
        let Some(dest) = crate::file_dialog::pick_save_png_path(&default_name) else {
            return Ok(None);
        };
        std::fs::write(&dest, &bytes).map_err(|e| e.to_string())?;
        Ok(Some(dest.to_string_lossy().into_owned()))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn list_queue_templates(state: State<'_, AppState>) -> Vec<QueueTemplate> {
    state.db.list_queue_templates()
}

#[tauri::command]
pub fn start_queue(
    queue_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<ActiveQueueSession>, String> {
    let tpl = state
        .db
        .list_queue_templates()
        .into_iter()
        .find(|q| q.id == queue_id)
        .ok_or_else(|| "سلسلة الأذكار غير موجودة.".to_string())?;
    let session = state.db.build_queue_session(&tpl).map_err(|e| e.to_string())?;
    state.pipeline.set_active_queue(Some(session.clone()));
    let snap = enrich_snapshot(
        &state,
        state.db.get_dashboard_snapshot().map_err(|e| e.to_string())?,
    );
    let _ = app.emit("tasbeeh://snapshot-updated", &snap);
    Ok(Some(session))
}

#[tauri::command]
pub fn skip_queue_step(app: AppHandle, state: State<'_, AppState>) -> Result<Option<ActiveQueueSession>, String> {
    let next = state.pipeline.skip_queue_step();
    let snap = enrich_snapshot(
        &state,
        state.db.get_dashboard_snapshot().map_err(|e| e.to_string())?,
    );
    let _ = app.emit("tasbeeh://snapshot-updated", &snap);
    Ok(next)
}

#[tauri::command]
pub fn stop_queue(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    state.pipeline.set_active_queue(None);
    let snap = enrich_snapshot(
        &state,
        state.db.get_dashboard_snapshot().map_err(|e| e.to_string())?,
    );
    let _ = app.emit("tasbeeh://snapshot-updated", &snap);
    Ok(())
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
    let snap = enrich_snapshot(
        &state,
        state.db.get_dashboard_snapshot().map_err(|e| e.to_string())?,
    );
    emit_snapshot_and_sync_hud(&app, &state, &snap);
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
    let snap = enrich_snapshot(
        &state,
        state.db.get_dashboard_snapshot().map_err(|e| e.to_string())?,
    );
    emit_snapshot_and_sync_hud(&app, &state, &snap);
    Ok(snap)
}

#[tauri::command]
pub fn undo_last_count(dhikr_id: Option<i64>, app: AppHandle, state: State<'_, AppState>) -> Result<UndoResult, String> {
    let mut undone = state.db.undo_last_count(dhikr_id).map_err(|e| e.to_string())?;
    undone.snapshot = enrich_snapshot(&state, undone.snapshot);
    let _ = app.emit("tasbeeh://snapshot-updated", &undone.snapshot);
    Ok(undone)
}
