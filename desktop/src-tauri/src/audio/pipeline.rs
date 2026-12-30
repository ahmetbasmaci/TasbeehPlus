use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use chrono::{Local, Utc};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};
use crossbeam_channel::{bounded, Receiver, Sender};
use parking_lot::Mutex;
use tauri::{AppHandle, Emitter};

use crate::ai::engine::{compute_rms, l2_normalize_in_place, AiEngine, SharedWhisper};
use crate::audio::listener::{ListenContext, Recognition, TasbeehListener};
use crate::audio::resample::StreamResampler;
use crate::config::AppPaths;
use crate::domain::matcher::{find_untracked_dhikr, is_pure_casual_filler_transcript, match_dhikrs};
use crate::domain::queues::ActiveQueueSession;
use crate::domain::{
    AppSettings, AudioDeviceInfo, DhikrHit, DhikrItem, FeedbackReportResult, FeedbackStorageInfo,
    PipelineStatus, RecognitionEvent, UserVoiceProfile,
};
use crate::storage::db::Database;

const TARGET_SAMPLE_RATE: u32 = 16_000;
/// Every live count keeps its own short clip, so this covers more than one long utterance.
const MAX_RECENT_CLIPS: usize = 30;

/// Whisper Large-v3-Turbo second opinion: only for complete utterances of a sensible length.
const VERIFY_MIN_SAMPLES: usize = 5_600;
const VERIFY_MAX_SAMPLES: usize = 144_000;
const VERIFY_MIN_RMS: f32 = 0.004;
const VERIFY_BELOW_CONFIDENCE: f32 = 0.56;
const VERIFY_FILLER_CERTAIN: f32 = 0.72;

static NEXT_CLIP_ID: AtomicU64 = AtomicU64::new(1);

struct CapturedClip {
    clip_id: u64,
    samples_16k: Vec<f32>,
    transcript: String,
    hits: Vec<DhikrHit>,
    already_reported: bool,
}

enum WorkerJob {
    /// Mono 16 kHz microphone audio, in order.
    Audio(Vec<f32>),
    /// Finish speech in progress (pause / stop) so its counts are not lost.
    FlushAudio,
    /// Rebuild the voice activity detector after its settings changed.
    ResetListener,
    ReloadEngine {
        settings: AppSettings,
        reply: Sender<Result<(String, String)>>,
    },
    EnrollAudio {
        samples: Vec<f32>,
        append_condition: bool,
        existing: Option<UserVoiceProfile>,
        reply: Sender<Result<UserVoiceProfile>>,
    },
    Shutdown,
}

struct CaptureState {
    _stream: Stream,
}

// SAFETY: cpal::Stream is kept alive on the owning pipeline lock and only created/dropped under mutex.
unsafe impl Send for CaptureState {}

struct SharedRuntime {
    settings: AppSettings,
    active_dhikrs: Vec<DhikrItem>,
    active_queue: Option<ActiveQueueSession>,
    voice_profile: Option<UserVoiceProfile>,
    status: PipelineStatus,
    enrollment_buffer: Vec<f32>,
    recent_clips: VecDeque<CapturedClip>,
}

pub struct AudioPipeline {
    paths: AppPaths,
    db: Database,
    app: AppHandle,
    shared: Arc<Mutex<SharedRuntime>>,
    is_listening: Arc<AtomicBool>,
    is_paused: Arc<AtomicBool>,
    is_enrolling: Arc<AtomicBool>,
    audio_error: Arc<AtomicBool>,
    last_audio_ms: Arc<AtomicU64>,
    latest_level_bits: Arc<AtomicU32>,
    snooze_until_ms: Arc<AtomicI64>,
    epoch_start: Instant,
    shutdown_flag: Arc<AtomicBool>,
    job_tx: Sender<WorkerJob>,
    capture: Arc<Mutex<Option<CaptureState>>>,
    _worker_handle: JoinHandle<()>,
    _watchdog_handle: JoinHandle<()>,
    _meter_handle: JoinHandle<()>,
}

struct StreamContext {
    shared: Arc<Mutex<SharedRuntime>>,
    is_paused: Arc<AtomicBool>,
    is_enrolling: Arc<AtomicBool>,
    audio_error: Arc<AtomicBool>,
    last_audio_ms: Arc<AtomicU64>,
    latest_level_bits: Arc<AtomicU32>,
    epoch_start: Instant,
    job_tx: Sender<WorkerJob>,
}

fn select_input_device(settings: &AppSettings) -> Result<cpal::Device> {
    let host = cpal::default_host();
    let devices: Vec<cpal::Device> = host
        .input_devices()
        .map(|d| d.collect())
        .unwrap_or_default();

    if let Some(wanted) = settings
        .microphone_device_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if let Some(matched) = devices
            .iter()
            .find(|d| d.name().ok().as_deref() == Some(wanted))
        {
            return Ok(matched.clone());
        }
        crate::logger::log(
            "AUDIO",
            &format!("Saved microphone '{wanted}' not found; falling back to default"),
        );
        return host
            .default_input_device()
            .or_else(|| devices.into_iter().next())
            .ok_or_else(|| anyhow!("لم يتم العثور على أي ميكروفون متصل."));
    }

    host.default_input_device()
        .or_else(|| devices.get(settings.microphone_device_index).cloned())
        .or_else(|| devices.into_iter().next())
        .ok_or_else(|| anyhow!("لم يتم العثور على أي ميكروفون متصل."))
}

fn open_capture_stream(settings: &AppSettings, ctx: &StreamContext) -> Result<CaptureState> {
    let device = select_input_device(settings)?;
    let supported = device
        .default_input_config()
        .map_err(|e| anyhow!("تعذر قراءة إعدادات الميكروفون: {e}"))?;

    let input_sr = supported.sample_rate().0;
    let channels = supported.channels() as usize;
    let sample_format = supported.sample_format();
    let stream_config: StreamConfig = supported.into();

    ctx.audio_error.store(false, Ordering::SeqCst);
    ctx.last_audio_ms
        .store(ctx.epoch_start.elapsed().as_millis() as u64, Ordering::Relaxed);

    let shared = Arc::clone(&ctx.shared);
    let is_paused = Arc::clone(&ctx.is_paused);
    let is_enrolling = Arc::clone(&ctx.is_enrolling);
    let last_audio_ms = Arc::clone(&ctx.last_audio_ms);
    let latest_level_bits = Arc::clone(&ctx.latest_level_bits);
    let epoch_start = ctx.epoch_start;
    let job_tx = ctx.job_tx.clone();

    let mut resampler = StreamResampler::new(input_sr, channels);

    // Runs on the real-time audio thread: zero IPC emits, bounded non-blocking enqueue.
    let mut on_audio = move |interleaved: &[f32]| {
        last_audio_ms.store(epoch_start.elapsed().as_millis() as u64, Ordering::Relaxed);
        let mono = resampler.process(interleaved);
        if mono.is_empty() {
            return;
        }

        let level = (compute_rms(&mono) * 5.2).clamp(0.0, 1.0);
        latest_level_bits.store(level.to_bits(), Ordering::Relaxed);

        if is_enrolling.load(Ordering::Relaxed) {
            if let Some(mut guard) = shared.try_lock() {
                if guard.enrollment_buffer.len() < TARGET_SAMPLE_RATE as usize * 20 {
                    guard.enrollment_buffer.extend_from_slice(&mono);
                }
            }
        } else if !is_paused.load(Ordering::Relaxed) {
            let _ = job_tx.try_send(WorkerJob::Audio(mono));
        }
    };

    let err_flag = Arc::clone(&ctx.audio_error);
    let err_fn = move |err| {
        crate::logger::log("AUDIO", &format!("WASAPI capture error: {err}"));
        err_flag.store(true, Ordering::SeqCst);
    };

    let stream = match sample_format {
        SampleFormat::F32 => device.build_input_stream(
            &stream_config,
            move |data: &[f32], _| on_audio(data),
            err_fn,
            None,
        )?,
        SampleFormat::I16 => device.build_input_stream(
            &stream_config,
            move |data: &[i16], _| {
                let f32_buf: Vec<f32> = data.iter().map(|&s| s as f32 / 32768.0).collect();
                on_audio(&f32_buf);
            },
            err_fn,
            None,
        )?,
        SampleFormat::U16 => device.build_input_stream(
            &stream_config,
            move |data: &[u16], _| {
                let f32_buf: Vec<f32> = data
                    .iter()
                    .map(|&s| (s as f32 - 32768.0) / 32768.0)
                    .collect();
                on_audio(&f32_buf);
            },
            err_fn,
            None,
        )?,
        other => return Err(anyhow!("تنسيق صوت الميكروفون غير مدعوم: {other:?}")),
    };

    stream
        .play()
        .map_err(|e| anyhow!("تعذر تشغيل بث الميكروفون: {e}"))?;

    Ok(CaptureState { _stream: stream })
}

impl AudioPipeline {
    pub fn new(paths: AppPaths, db: Database, app: AppHandle) -> Result<Arc<Self>> {
        let settings = db.get_settings().unwrap_or_default();
        let active_dhikrs = db.get_active_wird_dhikrs().unwrap_or_default();
        let voice_profile = db.get_voice_profile().unwrap_or(None);

        let initial_status = PipelineStatus {
            is_listening: false,
            is_paused: false,
            models_ready: false,
            has_voice_profile: voice_profile.is_some(),
            active_engine: settings.engine_mode.clone(),
            execution_provider: "cpu".to_string(),
            last_latency_ms: 0,
            status_message: "جاري تهيئة المحرك العالمي...".to_string(),
            accurate_available: paths.has_turbo_whisper_models(),
            is_reconnecting: false,
            snooze_until_epoch_ms: None,
            meeting_quiet_reason: None,
        };

        let shared = Arc::new(Mutex::new(SharedRuntime {
            settings: settings.clone(),
            active_dhikrs,
            active_queue: None,
            voice_profile,
            status: initial_status,
            enrollment_buffer: Vec::new(),
            recent_clips: VecDeque::with_capacity(MAX_RECENT_CLIPS),
        }));

        // Bounded queue prevents unbounded RAM growth while a slow engine reloads.
        let (job_tx, job_rx) = bounded::<WorkerJob>(256);
        let is_listening = Arc::new(AtomicBool::new(false));
        let is_paused = Arc::new(AtomicBool::new(false));
        let is_enrolling = Arc::new(AtomicBool::new(false));
        let audio_error = Arc::new(AtomicBool::new(false));
        let last_audio_ms = Arc::new(AtomicU64::new(0));
        let latest_level_bits = Arc::new(AtomicU32::new(0.0f32.to_bits()));
        let snooze_until_ms = Arc::new(AtomicI64::new(0));
        let epoch_start = Instant::now();
        let shutdown_flag = Arc::new(AtomicBool::new(false));
        let capture = Arc::new(Mutex::new(None));

        let worker_paths = paths.clone();
        let worker_db = db.clone();
        let worker_app = app.clone();
        let worker_shared = Arc::clone(&shared);

        let worker_handle = thread::Builder::new()
            .name("tasbeeh-ai-worker".into())
            .spawn(move || {
                run_ai_worker(worker_paths, worker_db, worker_app, worker_shared, job_rx);
            })?;

        let wd_shared = Arc::clone(&shared);
        let wd_listening = Arc::clone(&is_listening);
        let wd_paused = Arc::clone(&is_paused);
        let wd_enrolling = Arc::clone(&is_enrolling);
        let wd_error = Arc::clone(&audio_error);
        let wd_last_ms = Arc::clone(&last_audio_ms);
        let wd_level_bits = Arc::clone(&latest_level_bits);
        let wd_snooze = Arc::clone(&snooze_until_ms);
        let wd_shutdown = Arc::clone(&shutdown_flag);
        let wd_capture = Arc::clone(&capture);
        let wd_tx = job_tx.clone();
        let wd_app = app.clone();
        let wd_db = db.clone();

        let watchdog_handle = thread::Builder::new()
            .name("tasbeeh-audio-watchdog".into())
            .spawn(move || {
                const CHECK_EVERY: Duration = Duration::from_secs(3);
                const STALL_MS: u64 = 8_000;
                loop {
                    thread::sleep(CHECK_EVERY);
                    if wd_shutdown.load(Ordering::SeqCst) {
                        break;
                    }

                    // Check timed snooze auto-resume
                    let snooze_at = wd_snooze.load(Ordering::Relaxed);
                    if snooze_at > 0 && Utc::now().timestamp_millis() >= snooze_at {
                        wd_snooze.store(0, Ordering::SeqCst);
                        let settings = wd_shared.lock().settings.clone();
                        let ctx = StreamContext {
                            shared: Arc::clone(&wd_shared),
                            is_paused: Arc::clone(&wd_paused),
                            is_enrolling: Arc::clone(&wd_enrolling),
                            audio_error: Arc::clone(&wd_error),
                            last_audio_ms: Arc::clone(&wd_last_ms),
                            latest_level_bits: Arc::clone(&wd_level_bits),
                            epoch_start,
                            job_tx: wd_tx.clone(),
                        };
                        if let Ok(cap) = open_capture_stream(&settings, &ctx) {
                            *wd_capture.lock() = Some(cap);
                            wd_listening.store(true, Ordering::SeqCst);
                            wd_paused.store(false, Ordering::SeqCst);
                            let st = {
                                let mut guard = wd_shared.lock();
                                guard.status.is_listening = true;
                                guard.status.is_paused = false;
                                guard.status.snooze_until_epoch_ms = None;
                                guard.status.status_message = "يستمع الآن".to_string();
                                guard.status.clone()
                            };
                            let _ = wd_app.emit("tasbeeh://pipeline-status", &st);
                            crate::sync_tray_tooltip(&wd_app, &st);
                            crate::play_sound_if_enabled(&wd_app, crate::sound::SoundEffect::MicOn);
                        }
                    }

                    // Refresh quiet meeting / fullscreen indicator cleanly
                    let meeting_reason = wd_db
                        .get_settings()
                        .ok()
                        .filter(|s| s.meeting_mode_enabled)
                        .and_then(|_| crate::focus_guard::active_focus_reason())
                        .map(str::to_string);
                    {
                        let mut changed = None;
                        {
                            let mut guard = wd_shared.lock();
                            if guard.status.meeting_quiet_reason != meeting_reason {
                                guard.status.meeting_quiet_reason = meeting_reason;
                                changed = Some(guard.status.clone());
                            }
                        }
                        if let Some(st) = changed {
                            let _ = wd_app.emit("tasbeeh://pipeline-status", &st);
                        }
                    }

                    if !wd_listening.load(Ordering::SeqCst)
                        || wd_paused.load(Ordering::SeqCst)
                        || wd_enrolling.load(Ordering::SeqCst)
                    {
                        continue;
                    }
                    let now_ms = epoch_start.elapsed().as_millis() as u64;
                    let stalled = now_ms.saturating_sub(wd_last_ms.load(Ordering::Relaxed)) >= STALL_MS;
                    let errored = wd_error.load(Ordering::SeqCst);
                    if !errored && !stalled {
                        continue;
                    }

                    crate::logger::log(
                        "AUDIO",
                        if errored {
                            "Capture error detected; attempting reconnect"
                        } else {
                            "No audio callback for >= 8s; attempting reconnect"
                        },
                    );
                    *wd_capture.lock() = None;
                    let settings = {
                        let mut guard = wd_shared.lock();
                        guard.status.is_reconnecting = true;
                        guard.status.status_message = "جاري إعادة توصيل المايك...".to_string();
                        let st = guard.status.clone();
                        let s = guard.settings.clone();
                        let _ = wd_app.emit("tasbeeh://pipeline-status", &st);
                        crate::sync_tray_tooltip(&wd_app, &st);
                        s
                    };
                    let ctx = StreamContext {
                        shared: Arc::clone(&wd_shared),
                        is_paused: Arc::clone(&wd_paused),
                        is_enrolling: Arc::clone(&wd_enrolling),
                        audio_error: Arc::clone(&wd_error),
                        last_audio_ms: Arc::clone(&wd_last_ms),
                        latest_level_bits: Arc::clone(&wd_level_bits),
                        epoch_start,
                        job_tx: wd_tx.clone(),
                    };
                    match open_capture_stream(&settings, &ctx) {
                        Ok(cap) => {
                            if !wd_listening.load(Ordering::SeqCst) || wd_shutdown.load(Ordering::SeqCst) {
                                drop(cap);
                                continue;
                            }
                            *wd_capture.lock() = Some(cap);
                            let st = {
                                let mut guard = wd_shared.lock();
                                guard.status.is_reconnecting = false;
                                guard.status.status_message = if guard.status.is_paused {
                                    "متوقف مؤقتاً".to_string()
                                } else {
                                    "يستمع الآن".to_string()
                                };
                                guard.status.clone()
                            };
                            let _ = wd_app.emit("tasbeeh://pipeline-status", &st);
                            crate::sync_tray_tooltip(&wd_app, &st);
                            crate::logger::log("AUDIO", "Microphone reconnected successfully");
                        }
                        Err(err) => {
                            wd_error.store(true, Ordering::SeqCst);
                            let st = {
                                let mut guard = wd_shared.lock();
                                guard.status.is_reconnecting = true;
                                guard.status.status_message = "انقطع المايك — جاري المحاولة...".to_string();
                                guard.status.clone()
                            };
                            let _ = wd_app.emit("tasbeeh://pipeline-status", &st);
                            crate::sync_tray_tooltip(&wd_app, &st);
                            crate::logger::log("AUDIO", &format!("Reconnect attempt failed: {err}"));
                        }
                    }
                }
            })?;

        // Lightweight level meter broadcaster (~12 Hz, only while a window is actually open and visible).
        let meter_app = app.clone();
        let meter_level = Arc::clone(&latest_level_bits);
        let meter_listening = Arc::clone(&is_listening);
        let meter_shutdown = Arc::clone(&shutdown_flag);
        let meter_handle = thread::Builder::new()
            .name("tasbeeh-level-meter".into())
            .spawn(move || {
                let mut last_sent = -1.0f32;
                loop {
                    thread::sleep(Duration::from_millis(80));
                    if meter_shutdown.load(Ordering::SeqCst) {
                        break;
                    }
                    let has_visible_window = crate::has_visible_meter_window(&meter_app);
                    if !has_visible_window {
                        continue;
                    }
                    let level = if meter_listening.load(Ordering::Relaxed) {
                        f32::from_bits(meter_level.load(Ordering::Relaxed))
                    } else {
                        0.0
                    };
                    if (level - last_sent).abs() > 0.015 || (level == 0.0 && last_sent != 0.0) {
                        last_sent = level;
                        let _ = meter_app.emit("tasbeeh://audio-level", level);
                    }
                }
            })?;

        Ok(Arc::new(Self {
            paths,
            db,
            app,
            shared,
            is_listening,
            is_paused,
            is_enrolling,
            audio_error,
            last_audio_ms,
            latest_level_bits,
            snooze_until_ms,
            epoch_start,
            shutdown_flag,
            job_tx,
            capture,
            _worker_handle: worker_handle,
            _watchdog_handle: watchdog_handle,
            _meter_handle: meter_handle,
        }))
    }

    pub fn list_microphones(&self) -> Vec<AudioDeviceInfo> {
        let host = cpal::default_host();
        let default_name = host
            .default_input_device()
            .and_then(|d| d.name().ok())
            .unwrap_or_default();

        host.input_devices()
            .map(|iter| {
                iter.enumerate()
                    .map(|(idx, dev)| {
                        let name = dev
                            .name()
                            .unwrap_or_else(|_| format!("ميكروفون {}", idx + 1));
                        let is_default = !default_name.is_empty() && name == default_name;
                        AudioDeviceInfo {
                            index: idx,
                            name,
                            is_default,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn status(&self) -> PipelineStatus {
        self.shared.lock().status.clone()
    }

    pub fn is_listening(&self) -> bool {
        self.is_listening.load(Ordering::SeqCst)
    }

    pub fn active_queue(&self) -> Option<ActiveQueueSession> {
        self.shared.lock().active_queue.clone()
    }

    pub fn set_active_queue(&self, session: Option<ActiveQueueSession>) {
        self.shared.lock().active_queue = session;
    }

    pub fn advance_queue_hit(&self, dhikr_id: i64, delta: i64) -> (bool, bool, Option<ActiveQueueSession>) {
        let mut guard = self.shared.lock();
        let Some(session) = guard.active_queue.as_mut() else {
            return (false, false, None);
        };
        let (step_done, queue_done) = session.record_hit(dhikr_id, delta);
        let cloned = Some(session.clone());
        if queue_done {
            guard.active_queue = None;
        }
        (step_done, queue_done, cloned)
    }

    pub fn skip_queue_step(&self) -> Option<ActiveQueueSession> {
        let mut guard = self.shared.lock();
        let session = guard.active_queue.as_mut()?;
        session.skip_step();
        let cloned = session.clone();
        if session.completed {
            guard.active_queue = None;
            return None;
        }
        Some(cloned)
    }

    pub fn snooze_listening(&self, minutes: u32) -> PipelineStatus {
        let mins = minutes.clamp(1, 480) as i64;
        let until_ms = Utc::now().timestamp_millis() + mins * 60_000;
        self.snooze_until_ms.store(until_ms, Ordering::SeqCst);
        self.is_listening.store(false, Ordering::SeqCst);
        self.is_paused.store(false, Ordering::SeqCst);
        self.audio_error.store(false, Ordering::SeqCst);
        *self.capture.lock() = None;
        let _ = self.job_tx.try_send(WorkerJob::FlushAudio);
        self.latest_level_bits.store(0.0f32.to_bits(), Ordering::Relaxed);
        let _ = self.app.emit("tasbeeh://audio-level", 0.0f32);

        let st = {
            let mut guard = self.shared.lock();
            guard.status.is_listening = false;
            guard.status.is_paused = false;
            guard.status.is_reconnecting = false;
            guard.status.snooze_until_epoch_ms = Some(until_ms);
            guard.status.status_message = format!("متوقف مؤقتاً ({mins} دقيقة)");
            guard.status.clone()
        };
        self.emit_status(&st);
        st
    }

    pub fn cancel_snooze(&self) -> Result<PipelineStatus> {
        self.snooze_until_ms.store(0, Ordering::SeqCst);
        {
            let mut guard = self.shared.lock();
            guard.status.snooze_until_epoch_ms = None;
        }
        self.start_listening()
    }

    pub fn feedback_storage_info(&self) -> FeedbackStorageInfo {
        let mut clip_count = 0usize;
        let mut total_bytes = 0u64;
        fn walk(dir: &Path, count: &mut usize, bytes: &mut u64) {
            if let Ok(entries) = fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        walk(&path, count, bytes);
                    } else if let Ok(meta) = path.metadata() {
                        if path.extension().and_then(|e| e.to_str()) == Some("wav") {
                            *count += 1;
                        }
                        *bytes += meta.len();
                    }
                }
            }
        }
        walk(&self.paths.feedback_dir, &mut clip_count, &mut total_bytes);
        FeedbackStorageInfo {
            clip_count,
            total_bytes,
        }
    }

    pub fn clear_feedback_clips(&self) -> Result<FeedbackStorageInfo> {
        if self.paths.feedback_dir.exists() {
            fs::remove_dir_all(&self.paths.feedback_dir)?;
        }
        Ok(FeedbackStorageInfo {
            clip_count: 0,
            total_bytes: 0,
        })
    }

    pub fn refresh_dhikrs(&self) {
        if let Ok(dhikrs) = self.db.get_active_wird_dhikrs() {
            self.shared.lock().active_dhikrs = dhikrs;
        }
    }

    pub fn reload_from_db(&self) {
        let settings = self.db.get_settings().unwrap_or_default();
        let active_dhikrs = self.db.get_active_wird_dhikrs().unwrap_or_default();
        let voice_profile = self.db.get_voice_profile().unwrap_or(None);
        let st = {
            let mut guard = self.shared.lock();
            guard.settings = settings;
            guard.active_dhikrs = active_dhikrs;
            guard.status.has_voice_profile = voice_profile.is_some();
            guard.voice_profile = voice_profile;
            guard.status.clone()
        };
        let _ = self.job_tx.send(WorkerJob::ResetListener);
        self.emit_status(&st);
    }

    pub fn set_hud_settings(&self, hud: crate::domain::HudSettings) {
        self.shared.lock().settings.hud = hud;
    }

    pub fn apply_settings(&self, next: AppSettings) -> Result<PipelineStatus> {
        let prev = self.shared.lock().settings.clone();
        let engine_changed = prev.engine_mode != next.engine_mode;
        let mic_changed = prev.microphone_device_name != next.microphone_device_name
            || prev.microphone_device_index != next.microphone_device_index;
        let vad_changed = (prev.vad_threshold - next.vad_threshold).abs() > 0.01
            || prev.vad_min_silence_ms != next.vad_min_silence_ms;

        self.db.save_settings(&next)?;
        self.shared.lock().settings = next.clone();

        if engine_changed {
            let (tx, rx) = bounded(1);
            let _ = self.job_tx.send(WorkerJob::ReloadEngine {
                settings: next.clone(),
                reply: tx,
            });
            match rx.recv_timeout(Duration::from_secs(60)) {
                Ok(Ok((engine_name, provider))) => {
                    let mut guard = self.shared.lock();
                    guard.status.active_engine = engine_name;
                    guard.status.execution_provider = provider;
                    guard.status.models_ready = true;
                }
                Ok(Err(err)) => return Err(err),
                Err(_) => return Err(anyhow!("انتهت مهلة إعادة تحميل المحرك")),
            }
        }

        if vad_changed {
            let _ = self.job_tx.send(WorkerJob::ResetListener);
        }

        if mic_changed && self.is_listening.load(Ordering::SeqCst) {
            self.stop_listening();
            self.start_listening()?;
        }

        let st = self.status();
        self.emit_status(&st);
        Ok(st)
    }

    pub fn start_listening(&self) -> Result<PipelineStatus> {
        if !self.shared.lock().status.models_ready {
            return Err(anyhow!("النماذج لم تجهز بعد، يرجى الانتظار قليلاً."));
        }
        if self.is_listening.load(Ordering::SeqCst) {
            return Ok(self.resume_listening());
        }

        let settings = self.shared.lock().settings.clone();
        self.snooze_until_ms.store(0, Ordering::SeqCst);
        let ctx = StreamContext {
            shared: Arc::clone(&self.shared),
            is_paused: Arc::clone(&self.is_paused),
            is_enrolling: Arc::clone(&self.is_enrolling),
            audio_error: Arc::clone(&self.audio_error),
            last_audio_ms: Arc::clone(&self.last_audio_ms),
            latest_level_bits: Arc::clone(&self.latest_level_bits),
            epoch_start: self.epoch_start,
            job_tx: self.job_tx.clone(),
        };
        let cap = open_capture_stream(&settings, &ctx)?;

        *self.capture.lock() = Some(cap);
        self.is_listening.store(true, Ordering::SeqCst);
        self.is_paused.store(false, Ordering::SeqCst);

        let st = {
            let mut guard = self.shared.lock();
            guard.status.is_listening = true;
            guard.status.is_paused = false;
            guard.status.is_reconnecting = false;
            guard.status.snooze_until_epoch_ms = None;
            guard.status.status_message = "يستمع الآن".to_string();
            guard.status.clone()
        };
        self.emit_status(&st);
        Ok(st)
    }

    /// Unified stop/pause: releases the microphone stream cleanly so Bluetooth headsets
    /// return to high-quality A2DP stereo mode immediately.
    pub fn pause_listening(&self) -> PipelineStatus {
        self.stop_listening()
    }

    pub fn resume_listening(&self) -> PipelineStatus {
        self.start_listening().unwrap_or_else(|_| self.status())
    }

    pub fn stop_listening(&self) -> PipelineStatus {
        self.snooze_until_ms.store(0, Ordering::SeqCst);
        self.is_listening.store(false, Ordering::SeqCst);
        self.is_paused.store(false, Ordering::SeqCst);
        self.audio_error.store(false, Ordering::SeqCst);
        *self.capture.lock() = None;
        let _ = self.job_tx.try_send(WorkerJob::FlushAudio);
        self.latest_level_bits.store(0.0f32.to_bits(), Ordering::Relaxed);
        let _ = self.app.emit("tasbeeh://audio-level", 0.0f32);

        let st = {
            let mut guard = self.shared.lock();
            guard.status.is_listening = false;
            guard.status.is_paused = false;
            guard.status.is_reconnecting = false;
            guard.status.snooze_until_epoch_ms = None;
            guard.status.status_message = if guard.status.models_ready {
                "متوقف".to_string()
            } else {
                "جاري تهيئة المحرك...".to_string()
            };
            guard.status.clone()
        };
        self.emit_status(&st);
        st
    }

    pub fn enroll_voice_profile(
        &self,
        duration_secs: u64,
        append_condition: bool,
    ) -> Result<PipelineStatus> {
        let was_listening = self.is_listening.load(Ordering::SeqCst);
        let was_paused = self.is_paused.load(Ordering::SeqCst);

        if !was_listening {
            self.start_listening()?;
        } else if was_paused {
            self.resume_listening();
        }

        {
            let mut guard = self.shared.lock();
            guard.enrollment_buffer.clear();
        }
        self.is_enrolling.store(true, Ordering::SeqCst);

        let total_ms = duration_secs.clamp(4, 15) * 1000;
        let step_ms = 100u64;
        let mut elapsed = 0u64;
        while elapsed < total_ms {
            thread::sleep(Duration::from_millis(step_ms));
            elapsed += step_ms;
            let progress = (elapsed as f64 / total_ms as f64).min(1.0);
            let _ = self.app.emit("tasbeeh://enroll-progress", progress);
        }

        self.is_enrolling.store(false, Ordering::SeqCst);
        let (captured, existing) = {
            let mut guard = self.shared.lock();
            (
                std::mem::take(&mut guard.enrollment_buffer),
                guard.voice_profile.clone(),
            )
        };

        if !was_listening {
            self.stop_listening();
        } else if was_paused {
            self.pause_listening();
        }

        let (tx, rx) = bounded(1);
        self.job_tx
            .send(WorkerJob::EnrollAudio {
                samples: captured,
                append_condition,
                existing,
                reply: tx,
            })
            .map_err(|_| anyhow!("فشل إرسال الصوت لاستخراج البصمة"))?;

        let profile = rx
            .recv_timeout(Duration::from_secs(25))
            .map_err(|_| anyhow!("انتهت مهلة معالجة البصمة الصوتية"))??;

        self.db.save_voice_profile(&profile)?;
        let st = {
            let mut guard = self.shared.lock();
            guard.voice_profile = Some(profile);
            guard.status.has_voice_profile = true;
            guard.status.clone()
        };
        self.emit_status(&st);
        Ok(st)
    }

    pub fn clear_voice_profile(&self) -> Result<PipelineStatus> {
        self.db.clear_voice_profile()?;
        let st = {
            let mut guard = self.shared.lock();
            guard.voice_profile = None;
            guard.status.has_voice_profile = false;
            guard.status.clone()
        };
        self.emit_status(&st);
        Ok(st)
    }

    pub fn shutdown(&self) {
        self.shutdown_flag.store(true, Ordering::SeqCst);
        self.stop_listening();
        let _ = self.job_tx.send(WorkerJob::Shutdown);
    }

    pub fn report_false_positive(&self, clip_id: u64) -> Result<FeedbackReportResult> {
        let (samples, transcript, hits) = {
            let mut guard = self.shared.lock();
            let clip = guard
                .recent_clips
                .iter_mut()
                .find(|c| c.clip_id == clip_id)
                .ok_or_else(|| anyhow!("المقطع الصوتي لم يعد متاحاً في الذاكرة المؤقتة."))?;
            if clip.already_reported {
                return Err(anyhow!("تم تسجيل تصحيح هذا المقطع مسبقاً."));
            }
            clip.already_reported = true;
            (
                clip.samples_16k.clone(),
                clip.transcript.clone(),
                clip.hits.clone(),
            )
        };

        for hit in &hits {
            let _ = self.db.undo_recent_tasbeeh(hit.dhikr_id, hit.count);
        }

        let fp_dir = self.paths.feedback_dir.join("false_positives");
        fs::create_dir_all(&fp_dir)?;
        let stamp = Utc::now().format("%Y%m%d_%H%M%S");
        let file_name = format!("fp_{stamp}_{clip_id}.wav");
        let wav_path = fp_dir.join(&file_name);
        write_pcm16_wav(&wav_path, &samples, TARGET_SAMPLE_RATE)?;

        let rel_audio = format!("training/feedback/false_positives/{file_name}");
        let total = append_feedback_manifest(
            &self.paths.feedback_dir,
            &rel_audio,
            "",
            "false_positive",
            "false_positive",
            samples.len() as f32 / TARGET_SAMPLE_RATE as f32,
            &transcript,
        )?;

        let snapshot = self.db.get_dashboard_snapshot()?;
        Ok(FeedbackReportResult {
            saved_wav_path: rel_audio,
            total_feedback_clips: total,
            snapshot,
        })
    }

    pub fn report_missed_dhikr(
        &self,
        clip_id: u64,
        dhikr_id: i64,
        app: &AppHandle,
    ) -> Result<FeedbackReportResult> {
        let dhikr = self
            .db
            .get_dhikr_by_id(dhikr_id)?
            .ok_or_else(|| anyhow!("الذكر المحدد غير موجود."))?;

        let (samples, transcript) = {
            let mut guard = self.shared.lock();
            let clip = guard
                .recent_clips
                .iter_mut()
                .find(|c| c.clip_id == clip_id)
                .ok_or_else(|| anyhow!("المقطع الصوتي لم يعد متاحاً في الذاكرة المؤقتة."))?;
            if clip.already_reported {
                return Err(anyhow!("تم تسجيل تصحيح هذا المقطع مسبقاً."));
            }
            clip.already_reported = true;
            (clip.samples_16k.clone(), clip.transcript.clone())
        };

        let settings = self.db.get_settings().unwrap_or_default();
        if let Ok(Some(cel)) = self.db.record_tasbeeh(
            dhikr.id,
            1,
            0,
            &transcript,
            1.0,
            settings.celebrations_enabled,
        ) {
            crate::show_celebration_overlay(app, &cel);
        }

        let missed_dir = self.paths.feedback_dir.join("missed").join(&dhikr.key);
        fs::create_dir_all(&missed_dir)?;
        let stamp = Utc::now().format("%Y%m%d_%H%M%S");
        let file_name = format!("missed_{}_{stamp}_{clip_id}.wav", dhikr.key);
        let wav_path = missed_dir.join(&file_name);
        write_pcm16_wav(&wav_path, &samples, TARGET_SAMPLE_RATE)?;

        let rel_audio = format!("training/feedback/missed/{}/{file_name}", dhikr.key);
        let total = append_feedback_manifest(
            &self.paths.feedback_dir,
            &rel_audio,
            &dhikr.canonical_phrase,
            &dhikr.key,
            "missed_dhikr",
            samples.len() as f32 / TARGET_SAMPLE_RATE as f32,
            &transcript,
        )?;

        let snapshot = self.db.get_dashboard_snapshot()?;
        Ok(FeedbackReportResult {
            saved_wav_path: rel_audio,
            total_feedback_clips: total,
            snapshot,
        })
    }

    fn emit_status(&self, status: &PipelineStatus) {
        let _ = self.app.emit("tasbeeh://pipeline-status", status);
        crate::sync_tray_tooltip(&self.app, status);
    }
}

fn run_ai_worker(
    paths: AppPaths,
    db: Database,
    app: AppHandle,
    shared: Arc<Mutex<SharedRuntime>>,
    job_rx: Receiver<WorkerJob>,
) {
    let initial_settings = shared.lock().settings.clone();
    let mut engine = match AiEngine::load(&paths, &initial_settings) {
        Ok(eng) => {
            let expected_dim = eng.speaker_embedding_dim();
            let st = {
                let mut guard = shared.lock();
                // If an old 512-d CAM++ voice profile exists while ReDimNet2 (192-d) is active,
                // mark has_voice_profile=false cleanly so user knows to enroll the new multi-condition print
                if let Some(vp) = guard.voice_profile.as_ref() {
                    if vp.embedding.len() != expected_dim {
                        guard.status.has_voice_profile = false;
                    }
                }
                guard.status.models_ready = true;
                guard.status.active_engine = eng.active_engine.clone();
                guard.status.execution_provider = eng.execution_provider.clone();
                guard.status.status_message = "جاهز للاستماع".to_string();
                guard.status.clone()
            };
            let _ = app.emit("tasbeeh://pipeline-status", &st);
            crate::sync_tray_tooltip(&app, &st);
            Some(eng)
        }
        Err(err) => {
            crate::logger::log("AI", &format!("Failed to load AI engine: {err}"));
            let st = {
                let mut guard = shared.lock();
                guard.status.models_ready = false;
                guard.status.status_message = format!("خطأ في تحميل المحرك: {err}");
                guard.status.clone()
            };
            let _ = app.emit("tasbeeh://pipeline-status", &st);
            crate::sync_tray_tooltip(&app, &st);
            None
        }
    };

    let reporter = Reporter { db: db.clone(), app, shared: Arc::clone(&shared) };
    let verifier = spawn_verifier(reporter.clone());
    let mut listener = TasbeehListener::new(&paths, &initial_settings).ok();
    let mut results: Vec<Recognition> = Vec::new();

    while let Ok(first) = job_rx.recv() {
        // Take everything already queued as one batch: after a slow moment the listener catches up
        // with a single decode instead of working through a backlog.
        let mut audio: Vec<f32> = Vec::new();
        let mut next = Some(first);
        let mut control = None;
        while let Some(job) = next.take() {
            match job {
                WorkerJob::Audio(chunk) => {
                    audio.extend_from_slice(&chunk);
                    next = job_rx.try_recv().ok();
                }
                other => control = Some(other),
            }
        }

        let (settings, dhikrs, voice_profile) = {
            let guard = shared.lock();
            let mut list = guard.active_dhikrs.clone();
            if let Some(q) = guard.active_queue.as_ref() {
                if let Some(step) = q.steps.get(q.current_step) {
                    if !list.iter().any(|d| d.id == step.dhikr_id) {
                        if let Ok(Some(item)) = db.get_dhikr_by_id(step.dhikr_id) {
                            list.push(item);
                        }
                    }
                }
            }
            (guard.settings.clone(), list, guard.voice_profile.clone())
        };
        if let (Some(eng), Some(live)) = (engine.as_mut(), listener.as_mut()) {
            let mut ctx = ListenContext {
                engine: eng,
                settings: &settings,
                dhikrs: &dhikrs,
                voice_profile: voice_profile.as_ref(),
            };
            live.push(&audio, &mut ctx, &mut results);
            if matches!(control, Some(WorkerJob::FlushAudio)) {
                live.flush(&mut ctx, &mut results);
            } else {
                live.poll(&mut ctx, &mut results);
            }
            for result in results.drain(..) {
                let verify = wants_verification(eng, &result);
                let samples = verify.then(|| result.samples.clone());
                let job = samples.zip(eng.whisper_turbo.clone()).map(|(samples, whisper)| VerifyJob {
                    whisper,
                    samples,
                    already: result.utterance_hits.clone(),
                    speaker_similarity: result.speaker_similarity,
                    dhikrs: dhikrs.clone(),
                    settings: settings.clone(),
                });
                reporter.publish(result, &settings);
                if let Some(job) = job {
                    // Busy verifier: skip this second opinion rather than fall behind.
                    let _ = verifier.try_send(job);
                }
            }
        }

        let Some(job) = control else { continue };
        match job {
            WorkerJob::Shutdown => break,
            WorkerJob::Audio(_) | WorkerJob::FlushAudio => {}
            WorkerJob::ResetListener => {
                if let Ok(rebuilt) = TasbeehListener::new(&paths, &settings) {
                    listener = Some(rebuilt);
                }
            }
            WorkerJob::ReloadEngine { settings, reply } => {
                match AiEngine::load(&paths, &settings) {
                    Ok(new_eng) => {
                        let info = (
                            new_eng.active_engine.clone(),
                            new_eng.execution_provider.clone(),
                        );
                        engine = Some(new_eng);
                        let _ = reply.send(Ok(info));
                    }
                    Err(e) => {
                        let _ = reply.send(Err(e));
                    }
                }
            }
            WorkerJob::EnrollAudio {
                samples,
                append_condition,
                existing,
                reply,
            } => {
                let Some(eng) = engine.as_mut() else {
                    let _ = reply.send(Err(anyhow!("المحرك غير جاهز بعد")));
                    continue;
                };
                let res = compute_enrolled_profile(eng, &samples, append_condition, existing);
                let _ = reply.send(res);
            }
        }
    }
}

/// Saves counts, keeps the clip for one-click corrections, and notifies the UI.
#[derive(Clone)]
struct Reporter {
    db: Database,
    app: AppHandle,
    shared: Arc<Mutex<SharedRuntime>>,
}

impl Reporter {
    fn publish(&self, result: Recognition, settings: &AppSettings) {
        let mut queue_updated = false;
        let mut queue_celebration = None;
        let mut step_completed_sound = false;

        for hit in &result.hits {
            if let Ok(Some(celebration)) = self.db.record_tasbeeh(
                hit.dhikr_id,
                hit.count,
                1,
                &hit.matched_text,
                result.speaker_similarity,
                settings.celebrations_enabled,
            ) {
                crate::show_celebration_overlay(&self.app, &celebration);
            }

            let (step_done, queue_done, next_q) = {
                let mut guard = self.shared.lock();
                if let Some(session) = guard.active_queue.as_mut() {
                    let (sd, qd) = session.record_hit(hit.dhikr_id, hit.count);
                    let cloned = session.clone();
                    if qd {
                        guard.active_queue = None;
                    }
                    (sd, qd, Some(cloned))
                } else {
                    (false, false, None)
                }
            };
            if let Some(q) = next_q {
                if step_done || queue_done || q.steps.iter().any(|s| s.dhikr_id == hit.dhikr_id) {
                    queue_updated = true;
                }
                if queue_done {
                    queue_celebration = Some(crate::domain::CelebrationPayload {
                        dhikr_name: q.title,
                        daily_target: q.steps.iter().map(|s| s.target).sum(),
                        all_wirds_completed: false,
                    });
                } else if step_done {
                    step_completed_sound = true;
                }
            }
        }

        if step_completed_sound {
            crate::play_sound_if_enabled(&self.app, crate::sound::SoundEffect::StepComplete);
        }
        if let Some(cel) = queue_celebration {
            crate::show_celebration_overlay(&self.app, &cel);
        }

        let clip_id = NEXT_CLIP_ID.fetch_add(1, Ordering::Relaxed);
        let active_queue_clone = {
            let mut guard = self.shared.lock();
            guard.status.last_latency_ms = result.latency_ms;
            if guard.recent_clips.len() >= MAX_RECENT_CLIPS {
                guard.recent_clips.pop_front();
            }
            guard.recent_clips.push_back(CapturedClip {
                clip_id,
                samples_16k: result.samples,
                transcript: result.transcript.clone(),
                hits: result.hits.clone(),
                already_reported: false,
            });
            guard.active_queue.clone()
        };

        let untracked_dhikr = if result.hits.is_empty() && result.speaker_accepted {
            let active = self.shared.lock().active_dhikrs.clone();
            find_untracked_dhikr(&result.transcript, &active)
        } else {
            None
        };
        let event = RecognitionEvent {
            clip_id: Some(clip_id),
            timestamp: Local::now().format("%H:%M:%S").to_string(),
            transcript: result.transcript,
            speaker_similarity: result.speaker_similarity,
            speaker_accepted: result.speaker_accepted,
            latency_ms: result.latency_ms,
            // Live counts are settled, not previews: each one has its own clip and can be corrected.
            is_partial: false,
            classifier_confidence: Some(result.confidence),
            decision_source: result.decision.to_string(),
            untracked_dhikr,
            hits: result.hits,
        };
        let _ = self.app.emit("tasbeeh://speech-processed", &event);

        // Broadcast one authoritative snapshot so main + HUD stay perfectly in sync without racing.
        if !event.hits.is_empty() || queue_updated {
            if let Ok(mut snap) = self.db.get_dashboard_snapshot() {
                snap.active_queue = active_queue_clone;
                let _ = self.app.emit("tasbeeh://snapshot-updated", &snap);
            }
        }
    }
}

struct VerifyJob {
    whisper: SharedWhisper,
    samples: Vec<f32>,
    already: Vec<DhikrHit>,
    speaker_similarity: f32,
    dhikrs: Vec<DhikrItem>,
    settings: AppSettings,
}

fn wants_verification(eng: &AiEngine, result: &Recognition) -> bool {
    if !result.is_final
        || !result.speaker_accepted
        || !result.covers_utterance
        || !(VERIFY_MIN_SAMPLES..=VERIFY_MAX_SAMPLES).contains(&result.samples.len())
        || compute_rms(&result.samples) < VERIFY_MIN_RMS
    {
        return false;
    }
    let certain_filler =
        result.decision == "filler-veto" && result.confidence >= VERIFY_FILLER_CERTAIN;
    match eng.active_engine.as_str() {
        "whisper_turbo" => true,
        "pro_hybrid" => {
            (result.utterance_hits.is_empty() && !certain_filler)
                || result.confidence < VERIFY_BELOW_CONFIDENCE
        }
        _ => false,
    }
}

/// Whisper needs seconds per clip on a CPU, so it runs beside live counting and only adds what was missed.
fn spawn_verifier(reporter: Reporter) -> Sender<VerifyJob> {
    let (tx, rx) = bounded::<VerifyJob>(1);
    let spawned = thread::Builder::new()
        .name("tasbeeh-whisper-verifier".into())
        .spawn(move || {
            while let Ok(job) = rx.recv() {
                let started = Instant::now();
                let clean = crate::ai::fastconformer::preprocess_audio_for_speech(&job.samples);
                let text = job.whisper.lock().transcribe(TARGET_SAMPLE_RATE as i32, &clean);
                if text.is_empty() || is_pure_casual_filler_transcript(&text, &job.dhikrs) {
                    continue;
                }
                let mut hits = match_dhikrs(&text, &job.dhikrs, job.settings.fuzzy_match_threshold);
                for hit in &mut hits {
                    let counted = job.already.iter().find(|h| h.dhikr_id == hit.dhikr_id);
                    hit.count -= counted.map_or(0, |h| h.count);
                }
                hits.retain(|h| h.count > 0);
                if hits.is_empty() {
                    continue;
                }
                let result = Recognition {
                    utterance_hits: hits.clone(),
                    hits,
                    transcript: text,
                    confidence: 0.92,
                    decision: "whisper-turbo-pro",
                    latency_ms: started.elapsed().as_millis() as u64,
                    is_final: true,
                    speaker_similarity: job.speaker_similarity,
                    speaker_accepted: true,
                    samples: job.samples,
                    covers_utterance: true,
                };
                reporter.publish(result, &job.settings);
            }
        });
    if let Err(err) = spawned {
        eprintln!("[AI] Whisper verifier thread unavailable: {err}");
    }
    tx
}

fn compute_enrolled_profile(
    eng: &mut AiEngine,
    captured: &[f32],
    append_condition: bool,
    existing: Option<UserVoiceProfile>,
) -> Result<UserVoiceProfile> {
    let clean = eng.enhance_audio(captured, true);
    let win = (TARGET_SAMPLE_RATE as usize * 5) / 2; // 2.5s
    let hop = (TARGET_SAMPLE_RATE as usize * 5) / 4; // 1.25s
    let mut embeddings: Vec<Vec<f32>> = Vec::new();

    let mut start = 0usize;
    while start + win <= clean.len() {
        let slice = &clean[start..start + win];
        if compute_rms(slice) >= 0.006 {
            if let Some(emb) = eng.extract_speaker_embedding(slice) {
                embeddings.push(emb);
            }
        }
        start += hop;
    }

    if embeddings.is_empty() && clean.len() >= TARGET_SAMPLE_RATE as usize {
        if let Some(emb) = eng.extract_speaker_embedding(&clean) {
            embeddings.push(emb);
        }
    }

    if embeddings.is_empty() {
        return Err(anyhow!(
            "لم يتم التقاط صوت واضح كافٍ لتسجيل البصمة الصوتية. يرجى المحاولة بصوت أوضح."
        ));
    }

    let dim = embeddings[0].len();
    let mut avg = vec![0.0f32; dim];
    for emb in &embeddings {
        for (i, &val) in emb.iter().enumerate() {
            avg[i] += val;
        }
    }
    l2_normalize_in_place(&mut avg);

    let mut prototypes = Vec::new();
    let mut primary = avg.clone();
    let mut total_samples = embeddings.len() as i64;

    if append_condition {
        if let Some(prev) = existing {
            let compatible: Vec<Vec<f32>> = prev
                .all_prototypes()
                .into_iter()
                .filter(|p| p.len() == dim)
                .collect();
            if !compatible.is_empty() {
                primary = compatible[0].clone();
                prototypes.extend(compatible);
                total_samples += prev.sample_count;
            }
        }
    }
    // Keep up to 4 condition prototypes (e.g. normal, whisper, bluetooth, quiet room)
    prototypes.push(avg);
    if prototypes.len() > 4 {
        let excess = prototypes.len() - 4;
        prototypes.drain(1..1 + excess); // preserve primary[0] + latest conditions
    }

    Ok(UserVoiceProfile {
        display_name: "local_user".to_string(),
        embedding: primary,
        prototypes,
        sample_count: total_samples,
        updated_at_utc: Utc::now().to_rfc3339(),
    })
}

fn write_pcm16_wav(path: &Path, samples_16k: &[f32], sample_rate: u32) -> Result<()> {
    let num_samples = samples_16k.len() as u32;
    let data_bytes = num_samples * 2;
    let riff_size = 36 + data_bytes;

    let mut file = fs::File::create(path)?;
    file.write_all(b"RIFF")?;
    file.write_all(&riff_size.to_le_bytes())?;
    file.write_all(b"WAVE")?;
    file.write_all(b"fmt ")?;
    file.write_all(&16u32.to_le_bytes())?;
    file.write_all(&1u16.to_le_bytes())?;
    file.write_all(&1u16.to_le_bytes())?;
    file.write_all(&sample_rate.to_le_bytes())?;
    file.write_all(&(sample_rate * 2).to_le_bytes())?;
    file.write_all(&2u16.to_le_bytes())?;
    file.write_all(&16u16.to_le_bytes())?;
    file.write_all(b"data")?;
    file.write_all(&data_bytes.to_le_bytes())?;

    let mut pcm_bytes = Vec::with_capacity(samples_16k.len() * 2);
    for &s in samples_16k {
        let clamped = s.clamp(-1.0, 1.0);
        let q = (clamped * 32767.0).round() as i16;
        pcm_bytes.extend_from_slice(&q.to_le_bytes());
    }
    file.write_all(&pcm_bytes)?;
    Ok(())
}

fn append_feedback_manifest(
    feedback_dir: &Path,
    rel_audio: &str,
    text: &str,
    dhikr_key: &str,
    category: &str,
    duration_sec: f32,
    original_transcript: &str,
) -> Result<usize> {
    fs::create_dir_all(feedback_dir)?;
    let manifest_path = feedback_dir.join("feedback_manifest.jsonl");
    let entry = serde_json::json!({
        "audio": rel_audio,
        "text": text,
        "dhikr_key": dhikr_key,
        "category": category,
        "duration_sec": (duration_sec * 100.0).round() / 100.0,
        "original_transcript": original_transcript,
        "reported_at_utc": Utc::now().to_rfc3339(),
        "source_file": "user_feedback",
        "is_augmented": false,
    });

    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&manifest_path)?;
    writeln!(f, "{entry}")?;

    let total = fs::read_to_string(&manifest_path)
        .map(|s| s.lines().filter(|l| !l.trim().is_empty()).count())
        .unwrap_or(1);
    Ok(total)
}
