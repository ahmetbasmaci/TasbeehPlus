pub mod catalog;
pub mod matcher;
pub mod queues;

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DhikrVirtue {
    pub summary: String,
    pub hadith: String,
    pub source: String,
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
    pub virtue: Option<DhikrVirtue>,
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
    #[serde(default)]
    pub is_duration_finished: bool,
    pub progress_percent: f64,
    pub is_completed_today: bool,
    pub celebration_enabled: bool,
    pub virtue: Option<DhikrVirtue>,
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
    /// Counts per bucket, in the order of `StatsReport::series`.
    pub series: Vec<i64>,
    /// Days that reached the present daily target, out of the days the wird was active; 0 of 0 without a wird.
    pub completed_days: i64,
    pub goal_days: i64,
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
    /// The same length of time just before, cut at the same hour; `None` when it is not fully recorded.
    pub previous_total: Option<i64>,
    /// Every day of the period since the first count ever, up to today, zeros included.
    pub days: Vec<ChartBucket>,
    /// Counts per local hour of the day, 0 to 23.
    pub by_hour: Vec<i64>,
}

/// The most repeated dhikr of one period.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeriodLeader {
    /// "today" | "week" | "month" | "year" | "all", over the same days as [`StatsReport`].
    pub period: String,
    /// `None` when nothing was counted.
    pub display_name: Option<String>,
    pub count: i64,
    pub share_percent: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DhikrHabit {
    pub dhikr_id: i64,
    pub display_name: String,
    /// All counts ever, per local hour of the day, 0 to 23.
    pub by_hour: Vec<i64>,
    /// Days the daily goal was reached, out of the days it was active. Zero when it is not in the wird.
    pub completed_days: i64,
    pub goal_days: i64,
}

/// How often an hour of the day had any dhikr.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HourHabit {
    pub active_days: i64,
    /// Days on which this hour passed since counting began, within the last 30 days.
    pub days: i64,
}

/// What the whole history says, whatever period is on screen.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HabitsReport {
    pub leaders: Vec<PeriodLeader>,
    pub dhikrs: Vec<DhikrHabit>,
    pub hours: Vec<HourHabit>,
}

impl HabitsReport {
    pub const MIN_DAYS: i64 = 3;

    /// An hour that usually passes without dhikr.
    pub fn is_empty_hour(&self, hour: usize) -> bool {
        self.hours.get(hour).is_some_and(|h| h.days >= Self::MIN_DAYS && h.active_days == 0)
    }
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
    /// Consecutive days with dhikr, ending today (or yesterday, while today is still empty).
    pub streak_days: i64,
    #[serde(default)]
    pub grace_days_used_this_week: i64,
    /// Phrases offered when adding to the wird.
    pub suggested_phrases: Vec<String>,
    pub has_voice_profile: bool,
    #[serde(default)]
    pub active_queue: Option<queues::ActiveQueueSession>,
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
    /// The second, heavier model is on this computer, so the "more accurate" mode exists.
    pub accurate_available: bool,
    /// True while the audio watchdog is re-opening a disconnected microphone.
    #[serde(default)]
    pub is_reconnecting: bool,
    /// Unix timestamp in milliseconds when timed snooze automatically resumes listening.
    #[serde(default)]
    pub snooze_until_epoch_ms: Option<i64>,
    /// Non-empty when meeting/presentation quiet guard is actively suppressing pop-ups and sounds.
    #[serde(default)]
    pub meeting_quiet_reason: Option<String>,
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
    /// A built-in dhikr that was said but is not in the user's wird.
    pub untracked_dhikr: Option<String>,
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
pub struct FeedbackStorageInfo {
    pub clip_count: usize,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncDailyEntry {
    pub dhikr_key: String,
    pub phrase: String,
    pub date: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncBundle {
    pub schema_version: u32,
    pub app: String,
    pub exported_at_utc: String,
    pub entries: Vec<SyncDailyEntry>,
    pub checksum: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HudSettings {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_hud_layout")]
    pub layout: String, // "detailed" | "compact" | "minimal"
    #[serde(default = "default_hud_position")]
    pub position: String, // "top-left" | "top-right" | "bottom-left" | "bottom-right" | "custom"
    #[serde(default = "default_hud_opacity")]
    pub opacity: f32, // 0.72 ..= 1.0
    #[serde(default = "default_hud_scale")]
    pub scale: String, // "sm" | "md" | "lg"
    #[serde(default = "default_hud_accent")]
    pub accent: String, // "emerald" | "gold" | "obsidian"
    #[serde(default)]
    pub click_through: bool,
    #[serde(default)]
    pub collapsed: bool,
    #[serde(default = "default_true")]
    pub show_transcript: bool,
    #[serde(default = "default_true")]
    pub show_wirds: bool,
    #[serde(default = "default_hud_shortcut")]
    pub toggle_shortcut: String,
    #[serde(default = "default_hud_lock_shortcut")]
    pub lock_shortcut: String,
    #[serde(default = "default_mic_shortcut")]
    pub mic_shortcut: String,
    #[serde(default)]
    pub count_shortcut: String,
    #[serde(default)]
    pub monitor_name: Option<String>,
    #[serde(default)]
    pub custom_x: Option<f64>,
    #[serde(default)]
    pub custom_y: Option<f64>,
}

fn default_hud_layout() -> String {
    "detailed".to_string()
}
fn default_hud_position() -> String {
    "top-left".to_string()
}
fn default_hud_opacity() -> f32 {
    0.84
}
fn default_hud_scale() -> String {
    "sm".to_string()
}
fn default_hud_accent() -> String {
    "emerald".to_string()
}
fn default_hud_shortcut() -> String {
    "Ctrl+Alt+0".to_string()
}
fn default_hud_lock_shortcut() -> String {
    "Ctrl+Alt+1".to_string()
}
fn default_mic_shortcut() -> String {
    "Ctrl+Alt+2".to_string()
}

impl Default for HudSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            layout: default_hud_layout(),
            position: default_hud_position(),
            opacity: default_hud_opacity(),
            scale: default_hud_scale(),
            accent: default_hud_accent(),
            click_through: false,
            collapsed: false,
            show_transcript: true,
            show_wirds: true,
            toggle_shortcut: default_hud_shortcut(),
            lock_shortcut: default_hud_lock_shortcut(),
            mic_shortcut: default_mic_shortcut(),
            count_shortcut: String::new(),
            monitor_name: None,
            custom_x: None,
            custom_y: None,
        }
    }
}

impl HudSettings {
    pub fn clamp_opacity(&mut self) {
        self.opacity = self.opacity.clamp(0.72, 1.0);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    #[serde(default)]
    pub microphone_device_index: usize,
    #[serde(default)]
    pub microphone_device_name: Option<String>,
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
    #[serde(default)]
    pub quiet_hours_enabled: bool,
    /// Local hours; the range may cross midnight.
    #[serde(default = "default_quiet_start")]
    pub quiet_hours_start: u8,
    #[serde(default = "default_quiet_end")]
    pub quiet_hours_end: u8,
    #[serde(default = "default_true")]
    pub celebrations_enabled: bool,
    #[serde(default = "default_true")]
    pub sounds_enabled: bool,
    #[serde(default = "default_true")]
    pub denoiser_enabled: bool,
    #[serde(default = "default_true")]
    pub minimize_to_tray: bool,
    /// Starts the app automatically when the user signs into Windows.
    #[serde(default = "default_true")]
    pub launch_on_startup: bool,
    /// Look for a newer version and download it. Installing always waits for the user.
    #[serde(default = "default_true")]
    pub auto_update: bool,
    /// The welcome screen was finished or skipped.
    #[serde(default)]
    pub onboarded: bool,
    #[serde(default = "default_theme")]
    pub theme: String, // "dark" | "light" | "system"
    #[serde(default = "default_palette")]
    pub palette: String, // "warm" | "emerald" | "slate"
    #[serde(default = "default_true")]
    pub meeting_mode_enabled: bool,
    #[serde(default = "default_true")]
    pub streak_grace_enabled: bool,
    #[serde(default)]
    pub hud: HudSettings,
}

fn default_theme() -> String {
    "dark".to_string()
}
fn default_palette() -> String {
    "slate".to_string()
}
fn default_engine_mode() -> String {
    "fastconformer".to_string()
}
fn default_true() -> bool {
    true
}
fn default_speaker_threshold() -> f32 {
    0.48
}
/// Low enough for whispers: at 0.38 most of a whispered recording was never decoded at all (count_bench).
fn default_vad_threshold() -> f32 {
    0.25
}
fn default_vad_min_silence_ms() -> u32 {
    200
}
fn default_fuzzy_threshold() -> f32 {
    0.76
}
fn default_reminder_priority() -> u8 {
    1
}
fn default_quiet_start() -> u8 {
    22
}
fn default_quiet_end() -> u8 {
    7
}

impl AppSettings {
    pub fn is_quiet_at(&self, hour: u32) -> bool {
        let (start, end) = (u32::from(self.quiet_hours_start), u32::from(self.quiet_hours_end));
        self.quiet_hours_enabled
            && if start <= end { (start..end).contains(&hour) } else { hour >= start || hour < end }
    }

    pub fn sanitize(&mut self) {
        self.hud.clamp_opacity();
        self.speaker_threshold = self.speaker_threshold.clamp(0.25, 0.85);
        self.vad_threshold = self.vad_threshold.clamp(0.15, 0.85);
        self.vad_min_silence_ms = self.vad_min_silence_ms.clamp(120, 1000);
        self.fuzzy_match_threshold = self.fuzzy_match_threshold.clamp(0.55, 0.95);
        self.quiet_hours_start = self.quiet_hours_start.min(23);
        self.quiet_hours_end = self.quiet_hours_end.min(23);
        if !matches!(self.theme.as_str(), "dark" | "light" | "system") {
            self.theme = default_theme();
        }
        if !matches!(self.palette.as_str(), "warm" | "emerald" | "slate") {
            self.palette = default_palette();
        }
    }
}

/// What "undo" removed.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoResult {
    pub dhikr_name: Option<String>,
    pub count: i64,
    pub snapshot: DashboardSnapshot,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            microphone_device_index: 0,
            microphone_device_name: None,
            engine_mode: default_engine_mode(),
            speaker_verification_enabled: true,
            speaker_threshold: default_speaker_threshold(),
            vad_threshold: default_vad_threshold(),
            vad_min_silence_ms: default_vad_min_silence_ms(),
            fuzzy_match_threshold: default_fuzzy_threshold(),
            reminders_enabled: true,
            reminder_priority: default_reminder_priority(),
            quiet_hours_enabled: false,
            quiet_hours_start: default_quiet_start(),
            quiet_hours_end: default_quiet_end(),
            celebrations_enabled: true,
            sounds_enabled: true,
            denoiser_enabled: true,
            minimize_to_tray: true,
            launch_on_startup: true,
            auto_update: true,
            onboarded: false,
            theme: default_theme(),
            palette: default_palette(),
            meeting_mode_enabled: true,
            streak_grace_enabled: true,
            hud: HudSettings::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserVoiceProfile {
    pub display_name: String,
    pub embedding: Vec<f32>,
    #[serde(default)]
    pub prototypes: Vec<Vec<f32>>,
    pub sample_count: i64,
    pub updated_at_utc: String,
}

impl UserVoiceProfile {
    pub fn all_prototypes(&self) -> Vec<Vec<f32>> {
        if !self.prototypes.is_empty() {
            self.prototypes.clone()
        } else if !self.embedding.is_empty() {
            vec![self.embedding.clone()]
        } else {
            Vec::new()
        }
    }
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
