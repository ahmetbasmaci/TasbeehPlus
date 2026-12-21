pub mod matcher;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DhikrItem {
    pub id: i64,
    pub key: String,
    pub display_name: String,
    pub canonical_phrase: String,
    pub aliases: Vec<String>,
    pub is_custom: bool,
    pub is_enabled: bool,
    pub created_at_utc: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DhikrSummary {
    pub id: i64,
    pub key: String,
    pub display_name: String,
    pub canonical_phrase: String,
    pub aliases: Vec<String>,
    pub is_custom: bool,
    pub is_enabled: bool,
    pub has_voice_prototype: bool,
    pub prototype_sample_count: i64,
    pub today_count: i64,
    pub week_count: i64,
    pub month_count: i64,
    pub all_time_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WirdProgress {
    pub goal_id: i64,
    pub dhikr_id: i64,
    pub dhikr_key: String,
    pub dhikr_name: String,
    pub canonical_phrase: String,
    pub is_custom: bool,
    pub has_voice_prototype: bool,
    pub prototype_sample_count: i64,
    pub today_count: i64,
    pub all_time_count: i64,
    pub daily_target: i64,
    pub target_days: i64,
    pub days_elapsed: i64,
    pub progress_percent: f64,
    pub is_completed_today: bool,
    pub celebration_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DhikrPrototype {
    pub dhikr_id: i64,
    pub embedding: Vec<f32>,
    pub sample_count: i64,
    pub updated_at_utc: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyPoint {
    pub date: String,
    pub label: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChartBucket {
    pub key: String,
    pub label: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DhikrPeriodStat {
    pub dhikr_id: i64,
    pub display_name: String,
    pub is_custom: bool,
    pub period_count: i64,
    pub share_percent: f64,
    pub all_time_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatsReport {
    pub period: String,
    pub start_date: String,
    pub end_date: String,
    pub total_count: i64,
    pub series: Vec<ChartBucket>,
    pub per_dhikr: Vec<DhikrPeriodStat>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DashboardSnapshot {
    pub today_total: i64,
    pub week_total: i64,
    pub month_total: i64,
    pub all_time_total: i64,
    pub dhikrs: Vec<DhikrSummary>,
    pub wirds: Vec<WirdProgress>,
    pub daily_history: Vec<DailyPoint>,
    pub has_voice_profile: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PipelineStatus {
    pub is_listening: bool,
    pub is_paused: bool,
    pub models_ready: bool,
    pub has_voice_profile: bool,
    pub active_engine: String,
    pub execution_provider: String,
    pub last_latency_ms: u64,
    pub status_message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DhikrHit {
    pub dhikr_id: i64,
    pub display_name: String,
    pub count: i64,
    pub confidence: f32,
    pub matched_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecognitionEvent {
    pub clip_id: Option<u64>,
    pub timestamp: String,
    pub transcript: String,
    pub speaker_similarity: f32,
    pub speaker_accepted: bool,
    pub latency_ms: u64,
    pub is_partial: bool,
    pub classifier_confidence: Option<f32>,
    pub decision_source: String,
    pub hits: Vec<DhikrHit>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedbackReportResult {
    pub saved_wav_path: String,
    pub total_feedback_clips: usize,
    pub snapshot: DashboardSnapshot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDeviceInfo {
    pub index: usize,
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    #[serde(default)]
    pub microphone_device_index: usize,
    #[serde(default = "default_engine_mode")]
    pub engine_mode: String,
    #[serde(default = "default_true")]
    pub speaker_verification_enabled: bool,
    #[serde(default = "default_speaker_threshold")]
    pub speaker_threshold: f32,
    #[serde(default = "default_vad_threshold")]
    pub vad_threshold: f32,
    #[serde(default = "default_vad_min_silence_ms")]
    pub vad_min_silence_ms: u32,
    #[serde(default = "default_fuzzy_threshold")]
    pub fuzzy_match_threshold: f32,
    #[serde(default = "default_true")]
    pub reminders_enabled: bool,
    #[serde(default = "default_reminder_priority")]
    pub reminder_priority: u8,
    #[serde(default = "default_true")]
    pub celebrations_enabled: bool,
    #[serde(default = "default_true")]
    pub minimize_to_tray: bool,
}

fn default_engine_mode() -> String {
    "base".to_string()
}
fn default_true() -> bool {
    true
}
fn default_speaker_threshold() -> f32 {
    0.42
}
fn default_vad_threshold() -> f32 {
    0.35
}
fn default_vad_min_silence_ms() -> u32 {
    220
}
fn default_fuzzy_threshold() -> f32 {
    0.72
}
fn default_reminder_priority() -> u8 {
    1
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            microphone_device_index: 0,
            engine_mode: default_engine_mode(),
            speaker_verification_enabled: true,
            speaker_threshold: default_speaker_threshold(),
            vad_threshold: default_vad_threshold(),
            vad_min_silence_ms: default_vad_min_silence_ms(),
            fuzzy_match_threshold: default_fuzzy_threshold(),
            reminders_enabled: true,
            reminder_priority: default_reminder_priority(),
            celebrations_enabled: true,
            minimize_to_tray: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserVoiceProfile {
    pub display_name: String,
    pub embedding: Vec<f32>,
    pub sample_count: i64,
    pub updated_at_utc: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CelebrationPayload {
    pub dhikr_name: String,
    pub daily_target: i64,
    pub all_wirds_completed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderPayload {
    pub dhikr_name: String,
    pub phrase: String,
    pub subtitle: String,
    pub today_count: Option<i64>,
    pub daily_target: Option<i64>,
    pub remaining: Option<i64>,
    pub all_wirds_done: bool,
}
