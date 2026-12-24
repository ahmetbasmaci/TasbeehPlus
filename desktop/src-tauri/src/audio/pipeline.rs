use std::collections::{HashMap, VecDeque};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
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

use crate::ai::engine::{build_vad, compute_rms, l2_normalize_in_place, AiEngine};
use crate::ai::fastconformer::FastConformerResult;
use crate::config::AppPaths;
use crate::domain::matcher::{is_pure_casual_filler_transcript, match_dhikrs, normalize_arabic};
use crate::domain::{
    AppSettings, AudioDeviceInfo, DashboardSnapshot, DhikrHit, DhikrItem, FeedbackReportResult,
    PipelineStatus, RecognitionEvent, UserVoiceProfile,
};
use crate::storage::db::Database;

const TARGET_SAMPLE_RATE: u32 = 16_000;
const PARTIAL_TRIGGER_SAMPLES: usize = 21_600; // 1.35s active speech -> instant live tick
const PARTIAL_STEP_SAMPLES: usize = 18_400; // every +1.15s during uninterrupted rapid tasbeeh
const CONTINUOUS_SLICE_MAX_SAMPLES: usize = 96_000; // 6.0s -> commit breath-valley slice so unlimited continuous tasbeeh never drops counts
const CONTINUOUS_VALLEY_START: usize = 67_200; // 4.2s
const CONTINUOUS_VALLEY_END: usize = 92_800; // 5.8s
const MAX_PARTIAL_WINDOW_SAMPLES: usize = 96_000; // 6.0s cap aligned with valley slicer
const PRO_TURBO_MAX_SAMPLES: usize = 144_000; // 9.0s cap for Level-2 Whisper Large-v3-Turbo verifier
const SPEAKER_ROLLING_SAMPLES: usize = 44_800; // 2.8s rolling window for short-utterance SV stability
const STICKY_SPEAKER_LOCK_SECS: u64 = 12;
const MAX_RECENT_CLIPS: usize = 15;

// Calibrated acoustic guard thresholds (Level-1 Beam Search + Low-Conf Whisper Rescue)
const MIN_ASR_DIRECT_CONFIDENCE: f32 = 0.45;
const MIN_ASR_RESCUE_CONFIDENCE: f32 = 0.26;
const CTC_RESCUE_MIN_LLR: f32 = -0.36;
const CTC_RESCUE_MIN_MARGIN: f32 = 0.22;

static NEXT_CLIP_ID: AtomicU64 = AtomicU64::new(1);

struct CapturedClip {
    clip_id: u64,
    samples_16k: Vec<f32>,
    transcript: String,
    hits: Vec<DhikrHit>,
    already_reported: bool,
}

enum InferenceJob {
    Segment {
        samples: Vec<f32>,
        is_partial: bool,
    },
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
    vad_reset_requested: Arc<AtomicBool>,
    job_tx: Sender<InferenceJob>,
    capture: Mutex<Option<CaptureState>>,
    _worker_handle: JoinHandle<()>,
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
        };

        let shared = Arc::new(Mutex::new(SharedRuntime {
            settings: settings.clone(),
            active_dhikrs,
            voice_profile,
            status: initial_status,
            enrollment_buffer: Vec::new(),
            recent_clips: VecDeque::with_capacity(MAX_RECENT_CLIPS),
        }));

        let (job_tx, job_rx) = bounded::<InferenceJob>(24);

        let worker_paths = paths.clone();
        let worker_db = db.clone();
        let worker_app = app.clone();
        let worker_shared = Arc::clone(&shared);

        let worker_handle = thread::Builder::new()
            .name("tasbeeh-ai-worker".into())
            .spawn(move || {
                run_ai_worker(worker_paths, worker_db, worker_app, worker_shared, job_rx);
            })?;

        Ok(Arc::new(Self {
            paths,
            db,
            app,
            shared,
            is_listening: Arc::new(AtomicBool::new(false)),
            is_paused: Arc::new(AtomicBool::new(false)),
            is_enrolling: Arc::new(AtomicBool::new(false)),
            vad_reset_requested: Arc::new(AtomicBool::new(false)),
            job_tx,
            capture: Mutex::new(None),
            _worker_handle: worker_handle,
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

    pub fn refresh_dhikrs(&self) {
        if let Ok(dhikrs) = self.db.get_active_wird_dhikrs() {
            self.shared.lock().active_dhikrs = dhikrs;
        }
    }

    pub fn set_hud_settings(&self, hud: crate::domain::HudSettings) {
        self.shared.lock().settings.hud = hud;
    }

    pub fn apply_settings(&self, next: AppSettings) -> Result<PipelineStatus> {
        let prev = self.shared.lock().settings.clone();
        let engine_changed = prev.engine_mode != next.engine_mode;
        let mic_changed = prev.microphone_device_index != next.microphone_device_index;
        let vad_changed = (prev.vad_threshold - next.vad_threshold).abs() > 0.01
            || prev.vad_min_silence_ms != next.vad_min_silence_ms;

        self.db.save_settings(&next)?;
        self.shared.lock().settings = next.clone();

        if engine_changed {
            let (tx, rx) = bounded(1);
            let _ = self.job_tx.send(InferenceJob::ReloadEngine {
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
            self.vad_reset_requested.store(true, Ordering::SeqCst);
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
        let host = cpal::default_host();
        let devices: Vec<cpal::Device> = host
            .input_devices()
            .map(|d| d.collect())
            .unwrap_or_default();

        let device = devices
            .get(settings.microphone_device_index)
            .cloned()
            .or_else(|| host.default_input_device())
            .ok_or_else(|| anyhow!("لم يتم العثور على أي ميكروفون متصل."))?;

        let supported = device
            .default_input_config()
            .map_err(|e| anyhow!("تعذر قراءة إعدادات الميكروفون: {e}"))?;

        let input_sr = supported.sample_rate().0;
        let channels = supported.channels() as usize;
        let sample_format = supported.sample_format();
        let stream_config: StreamConfig = supported.into();

        let mut vad = build_vad(&self.paths, &settings)?;
        let vad_paths = self.paths.clone();
        let shared = Arc::clone(&self.shared);
        let is_paused = Arc::clone(&self.is_paused);
        let is_enrolling = Arc::clone(&self.is_enrolling);
        let vad_reset = Arc::clone(&self.vad_reset_requested);
        let job_tx = self.job_tx.clone();
        let app_handle = self.app.clone();

        let mut vad_remainder: Vec<f32> = Vec::with_capacity(2048);
        let mut active_speech_buf: Vec<f32> = Vec::with_capacity(TARGET_SAMPLE_RATE as usize * 8);
        let mut continuous_sliced_samples: usize = 0;
        let mut next_partial_at: usize = PARTIAL_TRIGGER_SAMPLES;
        let mut last_level_emit = Instant::now();

        let mut process_mono_16k = move |chunk_16k: &[f32]| {
            if chunk_16k.is_empty() {
                return;
            }

            if last_level_emit.elapsed() >= Duration::from_millis(33) {
                let rms = compute_rms(chunk_16k);
                let level = (rms * 5.2).clamp(0.0, 1.0);
                let _ = app_handle.emit("tasbeeh://audio-level", level);
                last_level_emit = Instant::now();
            }

            if is_enrolling.load(Ordering::Relaxed) {
                shared.lock().enrollment_buffer.extend_from_slice(chunk_16k);
                return;
            }

            if is_paused.load(Ordering::Relaxed) {
                return;
            }

            if vad_reset.swap(false, Ordering::SeqCst) {
                let cur_settings = shared.lock().settings.clone();
                if let Ok(new_vad) = build_vad(&vad_paths, &cur_settings) {
                    vad = new_vad;
                    vad_remainder.clear();
                    active_speech_buf.clear();
                    continuous_sliced_samples = 0;
                    next_partial_at = PARTIAL_TRIGGER_SAMPLES;
                }
            }

            let vad_win = vad.window_size();
            vad_remainder.extend_from_slice(chunk_16k);
            while vad_remainder.len() >= vad_win {
                let frame: Vec<f32> = vad_remainder.drain(..vad_win).collect();
                vad.accept_waveform(&frame);

                if vad.is_speech() {
                    active_speech_buf.extend_from_slice(&frame);

                    // Continuous-Tasbeeh Breath-Valley Slicer:
                    // When reciting continuously without pausing (>6s), commit a clean finalized slice
                    // at the lowest-energy micro-pause between 4.2s..5.8s so counts NEVER saturate!
                    if active_speech_buf.len() >= CONTINUOUS_SLICE_MAX_SAMPLES {
                        let valley = find_energy_valley(
                            &active_speech_buf,
                            CONTINUOUS_VALLEY_START,
                            CONTINUOUS_VALLEY_END.min(active_speech_buf.len()),
                        );
                        let finalized_chunk: Vec<f32> = active_speech_buf.drain(..valley).collect();
                        continuous_sliced_samples = continuous_sliced_samples.saturating_add(valley);
                        next_partial_at = PARTIAL_TRIGGER_SAMPLES;
                        if finalized_chunk.len() >= (TARGET_SAMPLE_RATE as usize / 4) {
                            let _ = job_tx.try_send(InferenceJob::Segment {
                                samples: finalized_chunk,
                                is_partial: false,
                            });
                        }
                    } else if active_speech_buf.len() >= next_partial_at {
                        // Live streaming burst trigger for instant real-time ticks
                        let snapshot = active_speech_buf.clone();
                        let _ = job_tx.try_send(InferenceJob::Segment {
                            samples: snapshot,
                            is_partial: true,
                        });
                        next_partial_at = active_speech_buf.len() + PARTIAL_STEP_SAMPLES;
                    }
                }

                while !vad.is_empty() {
                    let seg = vad.front();
                    vad.pop();
                    let tail_samples = if continuous_sliced_samples > 0 {
                        if seg.samples.len() > continuous_sliced_samples {
                            seg.samples[continuous_sliced_samples..].to_vec()
                        } else {
                            Vec::new()
                        }
                    } else {
                        seg.samples
                    };
                    active_speech_buf.clear();
                    continuous_sliced_samples = 0;
                    next_partial_at = PARTIAL_TRIGGER_SAMPLES;
                    if tail_samples.len() >= (TARGET_SAMPLE_RATE as usize / 4) {
                        let _ = job_tx.try_send(InferenceJob::Segment {
                            samples: tail_samples,
                            is_partial: false,
                        });
                    }
                }
            }
        };

        let err_fn = |err| eprintln!("[AUDIO] WASAPI capture error: {err}");

        let stream = match sample_format {
            SampleFormat::F32 => device.build_input_stream(
                &stream_config,
                move |data: &[f32], _| {
                    let mono = downmix_and_resample_f32(data, channels, input_sr);
                    process_mono_16k(&mono);
                },
                err_fn,
                None,
            )?,
            SampleFormat::I16 => device.build_input_stream(
                &stream_config,
                move |data: &[i16], _| {
                    let f32_buf: Vec<f32> = data.iter().map(|&s| s as f32 / 32768.0).collect();
                    let mono = downmix_and_resample_f32(&f32_buf, channels, input_sr);
                    process_mono_16k(&mono);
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
                    let mono = downmix_and_resample_f32(&f32_buf, channels, input_sr);
                    process_mono_16k(&mono);
                },
                err_fn,
                None,
            )?,
            other => return Err(anyhow!("تنسيق صوت الميكروفون غير مدعوم: {other:?}")),
        };

        stream
            .play()
            .map_err(|e| anyhow!("تعذر تشغيل بث الميكروفون: {e}"))?;

        *self.capture.lock() = Some(CaptureState { _stream: stream });
        self.is_listening.store(true, Ordering::SeqCst);
        self.is_paused.store(false, Ordering::SeqCst);

        let st = {
            let mut guard = self.shared.lock();
            guard.status.is_listening = true;
            guard.status.is_paused = false;
            guard.status.status_message = "يستمع الآن".to_string();
            guard.status.clone()
        };
        self.emit_status(&st);
        Ok(st)
    }

    pub fn pause_listening(&self) -> PipelineStatus {
        self.is_paused.store(true, Ordering::SeqCst);
        let st = {
            let mut guard = self.shared.lock();
            guard.status.is_paused = true;
            guard.status.status_message = "متوقف مؤقتاً".to_string();
            guard.status.clone()
        };
        self.emit_status(&st);
        st
    }

    pub fn resume_listening(&self) -> PipelineStatus {
        if !self.is_listening.load(Ordering::SeqCst) {
            return self.start_listening().unwrap_or_else(|_| self.status());
        }
        self.is_paused.store(false, Ordering::SeqCst);
        let st = {
            let mut guard = self.shared.lock();
            guard.status.is_paused = false;
            guard.status.status_message = "يستمع الآن".to_string();
            guard.status.clone()
        };
        self.emit_status(&st);
        st
    }

    pub fn stop_listening(&self) -> PipelineStatus {
        self.is_listening.store(false, Ordering::SeqCst);
        self.is_paused.store(false, Ordering::SeqCst);
        *self.capture.lock() = None;
        let _ = self.app.emit("tasbeeh://audio-level", 0.0f32);

        let st = {
            let mut guard = self.shared.lock();
            guard.status.is_listening = false;
            guard.status.is_paused = false;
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
            .send(InferenceJob::EnrollAudio {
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
        self.stop_listening();
        let _ = self.job_tx.try_send(InferenceJob::Shutdown);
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

    // Legacy IPC compatibility: FastConformer-CTC is natively open-vocabulary for all custom Wirds!
    pub fn enroll_dhikr_prototype(
        &self,
        _dhikr_id: i64,
        _duration_secs: u64,
    ) -> Result<DashboardSnapshot> {
        self.db.get_dashboard_snapshot()
    }

    pub fn clear_dhikr_prototype(&self, dhikr_id: i64) -> Result<DashboardSnapshot> {
        self.db.clear_dhikr_prototype(dhikr_id)?;
        self.db.get_dashboard_snapshot()
    }

    fn emit_status(&self, status: &PipelineStatus) {
        let _ = self.app.emit("tasbeeh://pipeline-status", status);
    }
}

fn run_ai_worker(
    paths: AppPaths,
    db: Database,
    app: AppHandle,
    shared: Arc<Mutex<SharedRuntime>>,
    job_rx: Receiver<InferenceJob>,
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
            Some(eng)
        }
        Err(err) => {
            let st = {
                let mut guard = shared.lock();
                guard.status.models_ready = false;
                guard.status.status_message = format!("خطأ في تحميل المحرك: {err}");
                guard.status.clone()
            };
            let _ = app.emit("tasbeeh://pipeline-status", &st);
            None
        }
    };

    let mut speaker_rolling: Vec<f32> = Vec::with_capacity(SPEAKER_ROLLING_SAMPLES + 16_000);
    let mut last_verified_at: Option<Instant> = None;
    let mut burst_counted: HashMap<i64, i64> = HashMap::new();

    while let Ok(job) = job_rx.recv() {
        match job {
            InferenceJob::Shutdown => break,
            InferenceJob::ReloadEngine { settings, reply } => {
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
            InferenceJob::EnrollAudio {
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
            InferenceJob::Segment {
                samples,
                is_partial,
            } => {
                let Some(eng) = engine.as_mut() else {
                    continue;
                };

                let (settings, dhikrs, voice_profile) = {
                    let guard = shared.lock();
                    (
                        guard.settings.clone(),
                        guard.active_dhikrs.clone(),
                        guard.voice_profile.clone(),
                    )
                };

                // 0. Universal Audio Preprocessing (80Hz High-Pass + Whisper AGC + GTCRN Denoiser)
                let clean_samples = eng.enhance_audio(&samples, settings.denoiser_enabled);

                // 1. Universal ReDimNet2-B3 Multi-Condition Speaker Verification + Sticky Lock
                let mut speaker_sim = 1.0f32;
                let mut speaker_accepted = true;
                let expected_dim = eng.speaker_embedding_dim();

                if settings.speaker_verification_enabled {
                    if let Some(profile) = voice_profile.as_ref() {
                        let protos: Vec<Vec<f32>> = profile
                            .all_prototypes()
                            .into_iter()
                            .filter(|p| p.len() == expected_dim)
                            .collect();

                        if !protos.is_empty() {
                            speaker_rolling.extend_from_slice(&clean_samples);
                            if speaker_rolling.len() > SPEAKER_ROLLING_SAMPLES {
                                let excess = speaker_rolling.len() - SPEAKER_ROLLING_SAMPLES;
                                speaker_rolling.drain(..excess);
                            }
                            let sv_window = if clean_samples.len() >= (TARGET_SAMPLE_RATE as usize * 18) / 10 {
                                &clean_samples[..]
                            } else {
                                &speaker_rolling[..]
                            };

                            if let Some(emb) = eng.extract_speaker_embedding(sv_window) {
                                let (raw_sim, z_score) =
                                    eng.verify_speaker_prototypes(&emb, &protos);
                                speaker_sim = raw_sim;

                                let lock_active = last_verified_at.is_some_and(|t| {
                                    t.elapsed() < Duration::from_secs(STICKY_SPEAKER_LOCK_SECS)
                                });

                                let base_thr = settings.speaker_threshold.clamp(0.30, 0.85);
                                let strong_match = raw_sim >= base_thr
                                    || (z_score >= 2.25 && raw_sim >= (base_thr - 0.06).max(0.34));

                                if strong_match {
                                    speaker_accepted = true;
                                    last_verified_at = Some(Instant::now());
                                } else if lock_active && raw_sim >= (base_thr - 0.10).max(0.34) {
                                    // Sticky Speaker Lock keeps short consecutive tasbeeh utterances alive!
                                    speaker_accepted = true;
                                } else {
                                    speaker_accepted = false;
                                    if raw_sim < 0.28 {
                                        last_verified_at = None;
                                    }
                                }
                            }
                        }
                    }
                }

                // 2. Level-1 FastConformer-CTC (Prefix Beam Search + Active-Wird Hotwords)
                //    + Level-2 Whisper Large-v3-Turbo (809M Deep Arabic LM Verifier / Pro Mode)
                let mut transcript = String::new();
                let mut latency_ms = 0u64;
                let mut delta_hits: Vec<DhikrHit> = Vec::new();
                let mut asr_conf: Option<f32> = None;
                let mut decision_source;

                if speaker_accepted {
                    let hotword_phrases: Vec<String> = dhikrs
                        .iter()
                        .filter(|d| d.is_enabled)
                        .flat_map(|d| {
                            std::iter::once(d.canonical_phrase.clone())
                                .chain(d.aliases.iter().cloned())
                        })
                        .collect();

                    let pure_turbo_final =
                        !is_partial && eng.active_engine == "whisper_turbo" && eng.has_turbo_verifier();

                    let mut total_hits: Vec<DhikrHit>;

                    if pure_turbo_final {
                        if let Some((turbo_text, turbo_ms)) = eng.transcribe_turbo_verifier(&clean_samples) {
                            transcript = turbo_text;
                            latency_ms = turbo_ms;
                            asr_conf = Some(0.92);
                            if transcript.is_empty() {
                                decision_source = "low-conf-reject".to_string();
                                total_hits = Vec::new();
                            } else if is_pure_casual_filler_transcript(&transcript, &dhikrs) {
                                decision_source = "filler-veto".to_string();
                                total_hits = Vec::new();
                            } else {
                                let turbo_hits =
                                    match_dhikrs(&transcript, &dhikrs, settings.fuzzy_match_threshold);
                                if !turbo_hits.is_empty() {
                                    decision_source = "whisper-turbo-pro".to_string();
                                    total_hits = turbo_hits;
                                } else {
                                    decision_source = "ignored-speech".to_string();
                                    total_hits = Vec::new();
                                }
                            }
                        } else {
                            decision_source = "low-conf-reject".to_string();
                            total_hits = Vec::new();
                        }
                    } else {
                        let fc_res = eng.transcribe_universal(&clean_samples, &hotword_phrases);
                        transcript = fc_res.text.clone();
                        latency_ms = fc_res.latency_ms;
                        asr_conf = Some(fc_res.mean_confidence);

                        total_hits = if transcript.is_empty()
                            || fc_res.mean_confidence < MIN_ASR_RESCUE_CONFIDENCE
                        {
                            decision_source = "low-conf-reject".to_string();
                            Vec::new()
                        } else if is_pure_casual_filler_transcript(&transcript, &dhikrs) {
                            decision_source = "filler-veto".to_string();
                            Vec::new()
                        } else {
                            let direct_hits = if fc_res.mean_confidence >= MIN_ASR_DIRECT_CONFIDENCE {
                                match_dhikrs(&transcript, &dhikrs, settings.fuzzy_match_threshold)
                            } else {
                                Vec::new()
                            };

                            if !direct_hits.is_empty() {
                                decision_source = "fastconformer".to_string();
                                direct_hits
                            } else if !is_partial && clean_samples.len() <= MAX_PARTIAL_WINDOW_SAMPLES {
                                // Open-vocabulary CTC Forward LLR Rescue (now also rescues low-confidence whispers >= 0.26!)
                                if let Some(rescued) = rescue_via_ctc_llr(eng, &fc_res, &dhikrs) {
                                    decision_source = "ctc-open-vocab".to_string();
                                    vec![rescued]
                                } else if fc_res.mean_confidence < MIN_ASR_DIRECT_CONFIDENCE {
                                    decision_source = "low-conf-reject".to_string();
                                    Vec::new()
                                } else {
                                    decision_source = "ignored-speech".to_string();
                                    Vec::new()
                                }
                            } else if fc_res.mean_confidence < MIN_ASR_DIRECT_CONFIDENCE {
                                decision_source = "low-conf-reject".to_string();
                                Vec::new()
                            } else {
                                decision_source = "ignored-speech".to_string();
                                Vec::new()
                            }
                        };

                        // Level-2 Pro Hybrid Deep Arabic Verifier (Whisper Large-v3-Turbo 809M):
                        // Runs automatically on finalized clips when FastConformer missed or was unsure,
                        // giving instant <120ms speed on clear tasbeeh + 809M Arabic LM rescue on hard clips!
                        let wants_pro_verify = !is_partial
                            && eng.active_engine == "pro_hybrid"
                            && eng.has_turbo_verifier()
                            && clean_samples.len() >= 5_600
                            && clean_samples.len() <= PRO_TURBO_MAX_SAMPLES
                            && compute_rms(&clean_samples) >= 0.004
                            && ((total_hits.is_empty()
                                && !(decision_source == "filler-veto"
                                    && fc_res.mean_confidence >= 0.72))
                                || fc_res.mean_confidence < 0.56);

                        if wants_pro_verify {
                            if let Some((turbo_text, turbo_ms)) =
                                eng.transcribe_turbo_verifier(&clean_samples)
                            {
                                latency_ms = latency_ms.saturating_add(turbo_ms);
                                if !turbo_text.is_empty()
                                    && !is_pure_casual_filler_transcript(&turbo_text, &dhikrs)
                                {
                                    let turbo_hits = match_dhikrs(
                                        &turbo_text,
                                        &dhikrs,
                                        settings.fuzzy_match_threshold,
                                    );
                                    let fc_count: i64 = total_hits.iter().map(|h| h.count).sum();
                                    let turbo_count: i64 =
                                        turbo_hits.iter().map(|h| h.count).sum();
                                    if turbo_count > fc_count {
                                        transcript = turbo_text;
                                        total_hits = turbo_hits;
                                        decision_source = "whisper-turbo-pro".to_string();
                                    }
                                }
                            }
                        }
                    }

                    for mut hit in total_hits {
                        let already = *burst_counted.get(&hit.dhikr_id).unwrap_or(&0);
                        if hit.count > already {
                            let delta = hit.count - already;
                            burst_counted.insert(hit.dhikr_id, hit.count);
                            hit.count = delta;
                            if let Ok(maybe_celebration) = db.record_tasbeeh(
                                hit.dhikr_id,
                                delta,
                                1,
                                &transcript,
                                speaker_sim,
                                settings.celebrations_enabled,
                            ) {
                                if let Some(cel) = maybe_celebration {
                                    crate::show_celebration_overlay(&app, &cel);
                                }
                            }
                            delta_hits.push(hit);
                        }
                    }
                } else {
                    decision_source = "speaker-rejected".to_string();
                }

                // Store finalized audio segments in rolling memory buffer for 1-click user mistake feedback
                let clip_id = if !is_partial && samples.len() >= (TARGET_SAMPLE_RATE as usize / 4) {
                    let id = NEXT_CLIP_ID.fetch_add(1, Ordering::Relaxed);
                    let mut guard = shared.lock();
                    if guard.recent_clips.len() >= MAX_RECENT_CLIPS {
                        guard.recent_clips.pop_front();
                    }
                    guard.recent_clips.push_back(CapturedClip {
                        clip_id: id,
                        samples_16k: samples,
                        transcript: transcript.clone(),
                        hits: delta_hits.clone(),
                        already_reported: false,
                    });
                    Some(id)
                } else {
                    None
                };

                if !is_partial {
                    burst_counted.clear();
                }

                // Emit event for final segments OR any partial segment that produced live delta hits
                if !is_partial || !delta_hits.is_empty() {
                    {
                        shared.lock().status.last_latency_ms = latency_ms;
                    }
                    let ev = RecognitionEvent {
                        clip_id,
                        timestamp: Local::now().format("%H:%M:%S").to_string(),
                        transcript,
                        speaker_similarity: speaker_sim,
                        speaker_accepted,
                        latency_ms,
                        is_partial,
                        classifier_confidence: asr_conf,
                        decision_source,
                        hits: delta_hits,
                    };
                    let _ = app.emit("tasbeeh://speech-processed", &ev);
                }
            }
        }
    }
}

/// Open-vocabulary CTC Forward LLR Rescue:
/// Works identically for ANY built-in OR brand-new user-added dhikr with ZERO retraining.
/// Rescues a slightly degraded Bluetooth/whisper utterance ONLY when:
/// 1. The CTC acoustic lattice strongly supports the dhikr (LLR >= -0.36)
/// 2. It beats the 2nd-best active dhikr AND all common everyday "Allah" fillers by >= 0.22
/// 3. The decoded text length is consistent with a single dhikr utterance (prevents long-sentence FPs).
fn rescue_via_ctc_llr(
    eng: &AiEngine,
    fc_res: &FastConformerResult,
    active_dhikrs: &[DhikrItem],
) -> Option<DhikrHit> {
    if fc_res.log_probs.is_empty() || active_dhikrs.is_empty() {
        return None;
    }
    let norm_tx = normalize_arabic(&fc_res.text);
    let tx_chars = norm_tx.chars().count();
    if tx_chars < 4 {
        return None;
    }

    let mut scores: Vec<(&DhikrItem, f32)> = Vec::new();
    for d in active_dhikrs.iter().filter(|x| x.is_enabled) {
        let mut best_for_d = -10.0f32;
        let candidates = std::iter::once(d.canonical_phrase.as_str())
            .chain(d.aliases.iter().map(String::as_str));
        for phrase in candidates {
            let p_chars = normalize_arabic(phrase).chars().count();
            // Length ratio guard: only rescue when utterance length is comparable to the dhikr
            if p_chars == 0 || tx_chars * 2 < p_chars || tx_chars > p_chars * 2 + 4 {
                continue;
            }
            let llr = eng.score_phrase_ctc_llr(fc_res, phrase);
            if llr > best_for_d {
                best_for_d = llr;
            }
        }
        if best_for_d > -9.0 {
            scores.push((d, best_for_d));
        }
    }

    scores.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let (best_dhikr, best_llr) = *scores.first()?;
    if best_llr < CTC_RESCUE_MIN_LLR {
        return None;
    }

    let second_llr = scores.get(1).map(|x| x.1).unwrap_or(-5.0);
    if best_llr - second_llr < CTC_RESCUE_MIN_MARGIN {
        return None;
    }

    // Compete against everyday "Allah" fillers in CTC lattice so "والله / إن شاء الله" NEVER rescue!
    const FILLER_COMPETITORS: &[&str] = &[
        "والله",
        "إن شاء الله",
        "ما شاء الله",
        "بسم الله",
        "يا الله",
        "الله يعطيك العافية",
        "الله يهديك",
        "الله يسلمك",
    ];
    for filler in FILLER_COMPETITORS {
        let f_llr = eng.score_phrase_ctc_llr(fc_res, filler);
        if f_llr + 0.15 >= best_llr {
            return None;
        }
    }

    Some(DhikrHit {
        dhikr_id: best_dhikr.id,
        display_name: best_dhikr.display_name.clone(),
        count: 1,
        confidence: (1.0 + best_llr).clamp(0.60, 0.99),
        matched_text: fc_res.text.clone(),
    })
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
        display_name: std::env::var("USERNAME").unwrap_or_else(|_| "User".into()),
        embedding: primary,
        prototypes,
        sample_count: total_samples,
        updated_at_utc: Utc::now().to_rfc3339(),
    })
}

fn downmix_and_resample_f32(interleaved: &[f32], channels: usize, input_sr: u32) -> Vec<f32> {
    let ch = channels.max(1);
    let frames = interleaved.len() / ch;
    if frames == 0 {
        return Vec::new();
    }

    let mut mono = Vec::with_capacity(frames);
    for f in 0..frames {
        let mut sum = 0.0f32;
        for c in 0..ch {
            sum += interleaved[f * ch + c];
        }
        mono.push(sum / ch as f32);
    }

    if input_sr == TARGET_SAMPLE_RATE || input_sr == 0 {
        return mono;
    }

    let ratio = input_sr as f64 / TARGET_SAMPLE_RATE as f64;
    let out_len = ((mono.len() as f64) / ratio).round().max(1.0) as usize;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let src_pos = (i as f64) * ratio;
        let idx0 = (src_pos.floor() as usize).min(mono.len() - 1);
        let idx1 = (idx0 + 1).min(mono.len() - 1);
        let frac = (src_pos - idx0 as f64) as f32;
        out.push(mono[idx0] * (1.0 - frac) + mono[idx1] * frac);
    }
    out
}

/// Finds the lowest-energy 40ms breath valley inside `[search_start..search_end]` so continuous
/// multi-repetition tasbeeh slices cleanly right between two repetitions instead of mid-word.
fn find_energy_valley(samples: &[f32], search_start: usize, search_end: usize) -> usize {
    const WIN: usize = 640; // 40ms at 16kHz
    const STEP: usize = 160; // 10ms hop
    let end = search_end.min(samples.len());
    if end <= search_start + WIN {
        return end.min(samples.len());
    }
    let mut best_idx = search_start + WIN / 2;
    let mut best_energy = f32::INFINITY;
    let mut pos = search_start;
    while pos + WIN <= end {
        let e = compute_rms(&samples[pos..pos + WIN]);
        if e < best_energy {
            best_energy = e;
            best_idx = pos + WIN / 2;
        }
        pos += STEP;
    }
    best_idx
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
