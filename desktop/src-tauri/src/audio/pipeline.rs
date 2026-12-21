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

use crate::ai::dhikr_classifier::ClassificationResult;
use crate::ai::engine::{
    build_silero_vad, compute_rms, cosine_similarity, l2_normalize_in_place, AiEngine,
};
use crate::config::AppPaths;
use crate::domain::matcher::{is_pure_casual_filler_transcript, match_dhikrs};
use crate::domain::{
    AppSettings, AudioDeviceInfo, DashboardSnapshot, DhikrHit, DhikrItem, DhikrPrototype,
    FeedbackReportResult, PipelineStatus, RecognitionEvent, UserVoiceProfile,
};
use crate::storage::db::Database;

const TARGET_SAMPLE_RATE: u32 = 16_000;
const VAD_WINDOW_SAMPLES: usize = 512;
const PARTIAL_TRIGGER_SAMPLES: usize = 21_600; // 1.35s active speech -> instant live tick
const PARTIAL_STEP_SAMPLES: usize = 19_200; // every +1.20s during uninterrupted speech
const SPEAKER_ROLLING_SAMPLES: usize = 41_600; // 2.6s rolling window
const MAX_RECENT_CLIPS: usize = 15;

// Calibrated Closed-Set Acoustic Classifier thresholds (validated at 0.0 FP/hr on 283 unseen everyday Arabic clips)
const CLASSIFIER_HIGH_CONF: f32 = 0.68;
const CLASSIFIER_CONSENSUS_CONF: f32 = 0.42;
const CLASSIFIER_FAST_REJECT_NOT_DHIKR: f32 = 0.72;
const CLASSIFIER_FAST_REJECT_TOP_MAX: f32 = 0.35;

// Few-Shot Voice Prototype thresholds (cosine similarity on 4096-dim Whisper encoder cross-KV embeddings)
const PROTOTYPE_HIGH_SIM: f32 = 0.82;
const PROTOTYPE_CONSENSUS_SIM: f32 = 0.68;
const PROTOTYPE_VETO_BELOW: f32 = 0.56;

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
        reply: Sender<Result<UserVoiceProfile>>,
    },
    EnrollDhikrPrototype {
        dhikr_id: i64,
        samples: Vec<f32>,
        reply: Sender<Result<DhikrPrototype>>,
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
    dhikr_prototypes: HashMap<i64, DhikrPrototype>,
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
        let dhikr_prototypes = db.get_all_dhikr_prototypes().unwrap_or_default();
        let voice_profile = db.get_voice_profile().unwrap_or(None);

        let initial_status = PipelineStatus {
            is_listening: false,
            is_paused: false,
            models_ready: false,
            has_voice_profile: voice_profile.is_some(),
            active_engine: settings.engine_mode.clone(),
            execution_provider: "cuda".to_string(),
            last_latency_ms: 0,
            status_message: "جاري تهيئة محرك الذكاء الاصطناعي...".to_string(),
        };

        let shared = Arc::new(Mutex::new(SharedRuntime {
            settings: settings.clone(),
            active_dhikrs,
            dhikr_prototypes,
            voice_profile,
            status: initial_status,
            enrollment_buffer: Vec::new(),
            recent_clips: VecDeque::with_capacity(MAX_RECENT_CLIPS),
        }));

        let (job_tx, job_rx) = bounded::<InferenceJob>(12);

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
            match rx.recv_timeout(Duration::from_secs(30)) {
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

        let mut vad = build_silero_vad(&self.paths, &settings)?;
        let vad_paths = self.paths.clone();
        let shared = Arc::clone(&self.shared);
        let is_paused = Arc::clone(&self.is_paused);
        let is_enrolling = Arc::clone(&self.is_enrolling);
        let vad_reset = Arc::clone(&self.vad_reset_requested);
        let job_tx = self.job_tx.clone();
        let app_handle = self.app.clone();

        let mut vad_remainder: Vec<f32> = Vec::with_capacity(2048);
        let mut active_speech_buf: Vec<f32> = Vec::with_capacity(TARGET_SAMPLE_RATE as usize * 8);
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
                if let Ok(new_vad) = build_silero_vad(&vad_paths, &cur_settings) {
                    vad = new_vad;
                    vad_remainder.clear();
                    active_speech_buf.clear();
                    next_partial_at = PARTIAL_TRIGGER_SAMPLES;
                }
            }

            vad_remainder.extend_from_slice(chunk_16k);
            while vad_remainder.len() >= VAD_WINDOW_SAMPLES {
                let frame: Vec<f32> = vad_remainder.drain(..VAD_WINDOW_SAMPLES).collect();
                vad.accept_waveform(&frame);

                if vad.is_speech() {
                    active_speech_buf.extend_from_slice(&frame);
                    // Live streaming burst trigger for uninterrupted rapid tasbeeh!
                    if active_speech_buf.len() >= next_partial_at {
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
                    active_speech_buf.clear();
                    next_partial_at = PARTIAL_TRIGGER_SAMPLES;
                    if seg.samples.len() >= (TARGET_SAMPLE_RATE as usize / 4) {
                        let _ = job_tx.try_send(InferenceJob::Segment {
                            samples: seg.samples,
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

    pub fn enroll_voice_profile(&self, duration_secs: u64) -> Result<PipelineStatus> {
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
        let captured = {
            let mut guard = self.shared.lock();
            std::mem::take(&mut guard.enrollment_buffer)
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
                reply: tx,
            })
            .map_err(|_| anyhow!("فشل إرسال الصوت لاستخراج البصمة"))?;

        let profile = rx
            .recv_timeout(Duration::from_secs(20))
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

        // Revert all false counts in SQLite immediately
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

        // Record the missed dhikr (+1) so user's count stays accurate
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

    pub fn enroll_dhikr_prototype(
        &self,
        dhikr_id: i64,
        duration_secs: u64,
    ) -> Result<DashboardSnapshot> {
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

        let total_ms = duration_secs.clamp(5, 16) * 1000;
        let step_ms = 100u64;
        let mut elapsed = 0u64;
        while elapsed < total_ms {
            thread::sleep(Duration::from_millis(step_ms));
            elapsed += step_ms;
            let progress = (elapsed as f64 / total_ms as f64).min(1.0);
            let _ = self.app.emit(
                "tasbeeh://dhikr-enroll-progress",
                serde_json::json!({ "dhikrId": dhikr_id, "progress": progress }),
            );
        }

        self.is_enrolling.store(false, Ordering::SeqCst);
        let captured = {
            let mut guard = self.shared.lock();
            std::mem::take(&mut guard.enrollment_buffer)
        };

        if !was_listening {
            self.stop_listening();
        } else if was_paused {
            self.pause_listening();
        }

        let (tx, rx) = bounded(1);
        self.job_tx
            .send(InferenceJob::EnrollDhikrPrototype {
                dhikr_id,
                samples: captured,
                reply: tx,
            })
            .map_err(|_| anyhow!("فشل إرسال الصوت لتدريب بصمة الذكر"))?;

        let proto = rx
            .recv_timeout(Duration::from_secs(25))
            .map_err(|_| anyhow!("انتهت مهلة معالجة بصمة الذكر الصوتية"))??;

        self.db.save_dhikr_prototype(&proto)?;
        {
            let mut guard = self.shared.lock();
            guard.dhikr_prototypes.insert(dhikr_id, proto);
        }
        self.db.get_dashboard_snapshot()
    }

    pub fn clear_dhikr_prototype(&self, dhikr_id: i64) -> Result<DashboardSnapshot> {
        self.db.clear_dhikr_prototype(dhikr_id)?;
        {
            let mut guard = self.shared.lock();
            guard.dhikr_prototypes.remove(&dhikr_id);
        }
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
            let st = {
                let mut guard = shared.lock();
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
            InferenceJob::EnrollAudio { samples, reply } => {
                let Some(eng) = engine.as_mut() else {
                    let _ = reply.send(Err(anyhow!("المحرك غير جاهز بعد")));
                    continue;
                };
                let res = compute_enrolled_profile(eng, &samples);
                let _ = reply.send(res);
            }
            InferenceJob::EnrollDhikrPrototype {
                dhikr_id,
                samples,
                reply,
            } => {
                let Some(eng) = engine.as_mut() else {
                    let _ = reply.send(Err(anyhow!("المحرك غير جاهز بعد")));
                    continue;
                };
                let cur_settings = shared.lock().settings.clone();
                let res = compute_dhikr_prototype(eng, &paths, &cur_settings, dhikr_id, &samples);
                let _ = reply.send(res);
            }
            InferenceJob::Segment {
                samples,
                is_partial,
            } => {
                let Some(eng) = engine.as_mut() else {
                    continue;
                };

                let (settings, dhikrs, dhikr_prototypes, voice_profile) = {
                    let guard = shared.lock();
                    (
                        guard.settings.clone(),
                        guard.active_dhikrs.clone(),
                        guard.dhikr_prototypes.clone(),
                        guard.voice_profile.clone(),
                    )
                };

                // 1. Speaker verification (CAM++)
                let mut speaker_sim = 1.0f32;
                let mut speaker_accepted = true;

                if settings.speaker_verification_enabled {
                    if let Some(profile) = voice_profile.as_ref() {
                        if !profile.embedding.is_empty() {
                            speaker_rolling.extend_from_slice(&samples);
                            if speaker_rolling.len() > SPEAKER_ROLLING_SAMPLES {
                                let excess = speaker_rolling.len() - SPEAKER_ROLLING_SAMPLES;
                                speaker_rolling.drain(..excess);
                            }
                            let window = if samples.len() >= TARGET_SAMPLE_RATE as usize * 2 {
                                &samples[..]
                            } else {
                                &speaker_rolling[..]
                            };
                            if let Some(emb) = eng.extract_embedding(window) {
                                speaker_sim = cosine_similarity(&emb, &profile.embedding);
                                speaker_accepted = speaker_sim >= settings.speaker_threshold;
                            }
                        }
                    }
                }

                // 2. Hybrid Closed-Set Acoustic Classifier + GPU/CPU Whisper Consensus
                let mut transcript = String::new();
                let mut latency_ms = 0u64;
                let mut delta_hits: Vec<DhikrHit> = Vec::new();
                let mut classifier_conf: Option<f32> = None;
                let mut decision_source = "whisper".to_string();

                if speaker_accepted {
                    let cls_res = eng.classify_dhikr(&samples);
                    let has_any_custom_prototype = dhikrs
                        .iter()
                        .any(|d| !eng.classifier_knows_key(&d.key) || dhikr_prototypes.contains_key(&d.id));
                    let all_active_known = !dhikrs.is_empty()
                        && !has_any_custom_prototype
                        && dhikrs.iter().all(|d| eng.classifier_knows_key(&d.key));

                    if let Some(cls) = cls_res.as_ref() {
                        latency_ms += cls.latency_ms;
                        classifier_conf = Some(cls.top_dhikr_prob);
                    }

                    // Fast-path veto: if all active Wirds are covered by the closed-set acoustic
                    // classifier AND it confidently detects everyday speech, skip Whisper completely!
                    let fast_rejected = all_active_known
                        && cls_res.as_ref().is_some_and(|c| {
                            c.not_dhikr_prob >= CLASSIFIER_FAST_REJECT_NOT_DHIKR
                                && c.top_dhikr_prob < CLASSIFIER_FAST_REJECT_TOP_MAX
                        });

                    let total_hits = if fast_rejected {
                        decision_source = "classifier-veto".to_string();
                        Vec::new()
                    } else {
                        let (text, w_ms) = eng.transcribe(&samples);
                        transcript = text;
                        latency_ms += w_ms;

                        // Hard veto for everyday casual Arabic expressions containing 'الله'
                        // (e.g. "والله", "إن شاء الله", "ما شاء الله", "بسم الله", "الله يعطيك العافية")
                        if is_pure_casual_filler_transcript(&transcript, &dhikrs) {
                            decision_source = "filler-veto".to_string();
                            Vec::new()
                        } else {
                            let whisper_hits = if !transcript.is_empty() {
                                match_dhikrs(&transcript, &dhikrs, settings.fuzzy_match_threshold)
                            } else {
                                Vec::new()
                            };

                            if let Some(cls) = cls_res.as_ref() {
                                let (resolved, src) = resolve_consensus_hits(
                                    cls,
                                    &whisper_hits,
                                    &dhikrs,
                                    &dhikr_prototypes,
                                    |k| eng.classifier_knows_key(k),
                                    samples.len(),
                                );
                                decision_source = src;
                                resolved
                            } else {
                                whisper_hits
                            }
                        }
                    };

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
                        classifier_confidence: classifier_conf,
                        decision_source,
                        hits: delta_hits,
                    };
                    let _ = app.emit("tasbeeh://speech-processed", &ev);
                }
            }
        }
    }
}

fn compute_enrolled_profile(eng: &mut AiEngine, captured: &[f32]) -> Result<UserVoiceProfile> {
    let win = (TARGET_SAMPLE_RATE as usize * 5) / 2; // 2.5s
    let hop = (TARGET_SAMPLE_RATE as usize * 5) / 4; // 1.25s
    let mut embeddings: Vec<Vec<f32>> = Vec::new();

    let mut start = 0usize;
    while start + win <= captured.len() {
        let slice = &captured[start..start + win];
        if compute_rms(slice) >= 0.008 {
            if let Some(emb) = eng.extract_embedding(slice) {
                embeddings.push(emb);
            }
        }
        start += hop;
    }

    if embeddings.is_empty() && captured.len() >= TARGET_SAMPLE_RATE as usize {
        if let Some(emb) = eng.extract_embedding(captured) {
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

    Ok(UserVoiceProfile {
        display_name: std::env::var("USERNAME").unwrap_or_else(|_| "User".into()),
        embedding: avg,
        sample_count: embeddings.len() as i64,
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

/// Hybrid Consensus Decision Layer (Acoustic Closed-Set Classifier + Whisper Free-Text):
/// - High-confidence acoustic classifier (>= 0.68) accepts even on degraded Bluetooth 8kHz audio
///   and uses Whisper's repetition count when multiple repetitions occurred in one breath.
/// - Borderline acoustic confidence (0.42..0.68) requires BOTH Classifier AND Whisper to agree.
/// - Low acoustic confidence (< 0.42) vetoes Whisper hallucinations on everyday Arabic speech.
/// - Custom user Wirds outside the classifier's known classes pass through Whisper cleanly.
fn resolve_consensus_hits<F>(
    cls: &ClassificationResult,
    whisper_hits: &[DhikrHit],
    active_dhikrs: &[DhikrItem],
    dhikr_prototypes: &HashMap<i64, DhikrPrototype>,
    is_known_key: F,
    num_samples: usize,
) -> (Vec<DhikrHit>, String)
where
    F: Fn(&str) -> bool,
{
    let mut final_hits: Vec<DhikrHit> = Vec::new();
    let mut source = "classifier-veto".to_string();

    let mut whisper_by_id: HashMap<i64, &DhikrHit> = HashMap::new();
    for h in whisper_hits {
        whisper_by_id.insert(h.dhikr_id, h);
    }

    // 1. Evaluate acoustic closed-set top prediction against active core Wirds
    if let Some(top_key) = cls.top_dhikr_key.as_deref() {
        if let Some(target_dhikr) = active_dhikrs.iter().find(|d| d.key == top_key) {
            let w_hit = whisper_by_id.get(&target_dhikr.id).copied();
            if cls.top_dhikr_prob >= CLASSIFIER_HIGH_CONF
                && cls.top_dhikr_prob > cls.not_dhikr_prob
            {
                let count = w_hit.map(|h| h.count.max(1)).unwrap_or(1);
                let matched_text = w_hit
                    .map(|h| h.matched_text.clone())
                    .unwrap_or_else(|| target_dhikr.canonical_phrase.clone());
                source = if w_hit.is_some() {
                    "consensus".to_string()
                } else {
                    "acoustic-classifier".to_string()
                };
                final_hits.push(DhikrHit {
                    dhikr_id: target_dhikr.id,
                    display_name: target_dhikr.display_name.clone(),
                    count,
                    confidence: cls.top_dhikr_prob,
                    matched_text,
                });
            } else if cls.top_dhikr_prob >= CLASSIFIER_CONSENSUS_CONF
                && cls.top_dhikr_prob + 0.08 >= cls.not_dhikr_prob
            {
                if let Some(wh) = w_hit {
                    source = "consensus".to_string();
                    final_hits.push(DhikrHit {
                        dhikr_id: target_dhikr.id,
                        display_name: target_dhikr.display_name.clone(),
                        count: wh.count.max(1),
                        confidence: 0.5 * (cls.top_dhikr_prob + wh.confidence),
                        matched_text: wh.matched_text.clone(),
                    });
                }
            }
        }
    }

    // 2. Evaluate user-trained Few-Shot Voice Prototypes (works for ANY custom or user-enrolled dhikr!)
    if !cls.feature_vec.is_empty() && !dhikr_prototypes.is_empty() {
        let mut best_proto: Option<(&DhikrItem, f32)> = None;
        for dhikr in active_dhikrs {
            if final_hits.iter().any(|h| h.dhikr_id == dhikr.id) {
                continue;
            }
            if let Some(proto) = dhikr_prototypes.get(&dhikr.id) {
                let sim = cosine_similarity(&cls.feature_vec, &proto.embedding);
                if best_proto.is_none_or(|(_, prev)| sim > prev) {
                    best_proto = Some((dhikr, sim));
                }
            }
        }

        if let Some((dhikr, sim)) = best_proto {
            let w_hit = whisper_by_id.get(&dhikr.id).copied();
            if sim >= PROTOTYPE_HIGH_SIM {
                let count = w_hit.map(|h| h.count.max(1)).unwrap_or(1);
                let matched_text = w_hit
                    .map(|h| h.matched_text.clone())
                    .unwrap_or_else(|| dhikr.canonical_phrase.clone());
                source = if w_hit.is_some() {
                    "consensus".to_string()
                } else {
                    "voice-prototype".to_string()
                };
                final_hits.push(DhikrHit {
                    dhikr_id: dhikr.id,
                    display_name: dhikr.display_name.clone(),
                    count,
                    confidence: sim,
                    matched_text,
                });
            } else if sim >= PROTOTYPE_CONSENSUS_SIM {
                if let Some(wh) = w_hit {
                    source = "consensus".to_string();
                    final_hits.push(DhikrHit {
                        dhikr_id: dhikr.id,
                        display_name: dhikr.display_name.clone(),
                        count: wh.count.max(1),
                        confidence: 0.5 * (sim + wh.confidence),
                        matched_text: wh.matched_text.clone(),
                    });
                }
            }
        }
    }

    // 3. Secondary Whisper hits:
    //    - Custom Wirds WITHOUT a voice prototype fall back cleanly to Whisper.
    //    - Custom Wirds WITH a voice prototype are vetoed if prototype sim < PROTOTYPE_VETO_BELOW.
    //    - Long chained multi-dhikr breaths (>3.5s) where not_dhikr < 0.25 allow high-confidence secondary hits.
    let is_long_dhikr_chain =
        num_samples >= (TARGET_SAMPLE_RATE as usize * 7) / 2 && cls.not_dhikr_prob < 0.25;

    for wh in whisper_hits {
        if final_hits.iter().any(|h| h.dhikr_id == wh.dhikr_id) {
            continue;
        }
        let Some(dhikr) = active_dhikrs.iter().find(|d| d.id == wh.dhikr_id) else {
            continue;
        };

        if !is_known_key(&dhikr.key) {
            if let Some(proto) = dhikr_prototypes.get(&dhikr.id) {
                let sim = if !cls.feature_vec.is_empty() {
                    cosine_similarity(&cls.feature_vec, &proto.embedding)
                } else {
                    1.0
                };
                if sim < PROTOTYPE_VETO_BELOW {
                    continue;
                }
            }
            final_hits.push(wh.clone());
            if source == "classifier-veto" {
                source = "whisper-custom".to_string();
            }
        } else if is_long_dhikr_chain && wh.confidence >= 0.90 {
            final_hits.push(wh.clone());
            source = "consensus".to_string();
        }
    }

    (final_hits, source)
}

fn compute_dhikr_prototype(
    eng: &mut AiEngine,
    paths: &AppPaths,
    settings: &AppSettings,
    dhikr_id: i64,
    captured: &[f32],
) -> Result<DhikrPrototype> {
    let mut segments: Vec<Vec<f32>> = Vec::new();

    // Slice spoken repetitions cleanly using Silero VAD
    if let Ok(mut vad) = build_silero_vad(paths, settings) {
        for chunk in captured.chunks(VAD_WINDOW_SAMPLES) {
            if chunk.len() == VAD_WINDOW_SAMPLES {
                vad.accept_waveform(chunk);
                while !vad.is_empty() {
                    let seg = vad.front();
                    vad.pop();
                    if seg.samples.len() >= (TARGET_SAMPLE_RATE as usize / 3)
                        && compute_rms(&seg.samples) >= 0.006
                    {
                        segments.push(seg.samples);
                    }
                }
            }
        }
    }

    // Fallback to sliding windows if the user spoke continuously without pauses
    if segments.is_empty() {
        let win = (TARGET_SAMPLE_RATE as usize * 22) / 10; // 2.2s
        let hop = (TARGET_SAMPLE_RATE as usize * 15) / 10; // 1.5s
        let mut start = 0usize;
        while start + win <= captured.len() {
            let slice = &captured[start..start + win];
            if compute_rms(slice) >= 0.008 {
                segments.push(slice.to_vec());
            }
            start += hop;
        }
    }

    if segments.is_empty() && captured.len() >= (TARGET_SAMPLE_RATE as usize / 2) {
        if compute_rms(captured) >= 0.006 {
            segments.push(captured.to_vec());
        }
    }

    let mut embeddings: Vec<Vec<f32>> = Vec::new();
    for seg in &segments {
        if let Some(emb) = eng.extract_dhikr_prototype(seg) {
            embeddings.push(emb);
        }
    }

    if embeddings.is_empty() {
        return Err(anyhow!(
            "لم يتم التقاط صوت واضح كافٍ لتدريب الذكر. يرجى تكرار الذكر 3 إلى 5 مرات بصوت واضح."
        ));
    }

    let dim = embeddings[0].len();
    let mut avg = vec![0.0f32; dim];
    for emb in &embeddings {
        for (i, &v) in emb.iter().enumerate() {
            avg[i] += v;
        }
    }
    l2_normalize_in_place(&mut avg);

    Ok(DhikrPrototype {
        dhikr_id,
        embedding: avg,
        sample_count: embeddings.len() as i64,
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
    file.write_all(&16u32.to_le_bytes())?; // PCM fmt chunk size
    file.write_all(&1u16.to_le_bytes())?; // AudioFormat = PCM
    file.write_all(&1u16.to_le_bytes())?; // Mono
    file.write_all(&sample_rate.to_le_bytes())?;
    file.write_all(&(sample_rate * 2).to_le_bytes())?; // ByteRate
    file.write_all(&2u16.to_le_bytes())?; // BlockAlign
    file.write_all(&16u16.to_le_bytes())?; // BitsPerSample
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
