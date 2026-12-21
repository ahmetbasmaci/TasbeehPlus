use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use tauri::{AppHandle, Manager, State};

use crate::audio::pipeline::AudioPipeline;
use crate::domain::{
    AppSettings, AudioDeviceInfo, CelebrationPayload, DashboardSnapshot, FeedbackReportResult,
    PipelineStatus, ReminderPayload, StatsReport,
};
use crate::storage::db::Database;

static REMINDER_PREVIEW_COUNTER: AtomicUsize = AtomicUsize::new(0);

pub struct AppState {
    pub db: Database,
    pub pipeline: Arc<AudioPipeline>,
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
    state: State<'_, AppState>,
) -> Result<PipelineStatus, String> {
    state
        .pipeline
        .apply_settings(settings)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_microphones(state: State<'_, AppState>) -> Vec<AudioDeviceInfo> {
    state.pipeline.list_microphones()
}

#[tauri::command]
pub fn start_listening(state: State<'_, AppState>) -> Result<PipelineStatus, String> {
    state.pipeline.start_listening().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn pause_listening(state: State<'_, AppState>) -> PipelineStatus {
    state.pipeline.pause_listening()
}

#[tauri::command]
pub fn resume_listening(state: State<'_, AppState>) -> PipelineStatus {
    state.pipeline.resume_listening()
}

#[tauri::command]
pub fn stop_listening(state: State<'_, AppState>) -> PipelineStatus {
    state.pipeline.stop_listening()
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
    state.db.get_dashboard_snapshot().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn create_wird_goal(
    phrase: String,
    daily_target: i64,
    target_days: i64,
    celebration_enabled: bool,
    state: State<'_, AppState>,
) -> Result<DashboardSnapshot, String> {
    state
        .db
        .create_wird_goal(&phrase, daily_target, target_days, celebration_enabled)
        .map_err(|e| e.to_string())?;
    state.pipeline.refresh_dhikrs();
    state.db.get_dashboard_snapshot().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_wird_goal(
    goal_id: i64,
    state: State<'_, AppState>,
) -> Result<DashboardSnapshot, String> {
    state
        .db
        .delete_wird_goal(goal_id)
        .map_err(|e| e.to_string())?;
    state.pipeline.refresh_dhikrs();
    state.db.get_dashboard_snapshot().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn enroll_voice_profile(
    duration_secs: u64,
    state: State<'_, AppState>,
) -> Result<PipelineStatus, String> {
    let pipeline = Arc::clone(&state.pipeline);
    tauri::async_runtime::spawn_blocking(move || pipeline.enroll_voice_profile(duration_secs))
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
    state: State<'_, AppState>,
) -> Result<FeedbackReportResult, String> {
    state
        .pipeline
        .report_false_positive(clip_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn report_missed_dhikr(
    clip_id: u64,
    dhikr_id: i64,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<FeedbackReportResult, String> {
    state
        .pipeline
        .report_missed_dhikr(clip_id, dhikr_id, &app)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn enroll_dhikr_prototype(
    dhikr_id: i64,
    duration_secs: u64,
    state: State<'_, AppState>,
) -> Result<DashboardSnapshot, String> {
    let pipeline = Arc::clone(&state.pipeline);
    tauri::async_runtime::spawn_blocking(move || {
        pipeline.enroll_dhikr_prototype(dhikr_id, duration_secs)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn clear_dhikr_prototype(
    dhikr_id: i64,
    state: State<'_, AppState>,
) -> Result<DashboardSnapshot, String> {
    state
        .pipeline
        .clear_dhikr_prototype(dhikr_id)
        .map_err(|e| e.to_string())
}
