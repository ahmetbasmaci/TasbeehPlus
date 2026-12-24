use std::sync::Arc;

use anyhow::{anyhow, Result};
use parking_lot::Mutex;

use crate::ai::fastconformer::{
    preprocess_audio_for_speech, FastConformerEngine, FastConformerResult,
};
use crate::ai::sherpa_ffi::{EmbeddingExtractor, GtcrnDenoiser, SileroVad, WhisperRecognizer};
use crate::ai::speaker_redimnet::ReDimNetSpeakerVerifier;
use crate::config::AppPaths;
use crate::domain::AppSettings;

/// Shared so the slow Whisper pass can run on its own thread without blocking live counting.
pub type SharedWhisper = Arc<Mutex<WhisperRecognizer>>;

pub struct AiEngine {
    pub fastconformer: Option<FastConformerEngine>,
    pub whisper_turbo: Option<SharedWhisper>,
    pub whisper_fallback: Option<WhisperRecognizer>,
    pub denoiser: Option<GtcrnDenoiser>,
    pub redimnet: Option<ReDimNetSpeakerVerifier>,
    pub legacy_speaker: Option<EmbeddingExtractor>,
    pub active_engine: String,
    pub execution_provider: String,
}

impl AiEngine {
    pub fn load(paths: &AppPaths, settings: &AppSettings) -> Result<Self> {
        let mut fastconformer = None;
        let mut whisper_turbo = None;
        let mut whisper_fallback = None;
        let active_engine;
        let execution_provider = "cpu".to_string();

        let cpu_threads = std::thread::available_parallelism()
            .map(|n| (n.get().min(6) as i32).max(2))
            .unwrap_or(4);

        // Whisper runs beside live counting, so it only gets half of the CPU.
        let turbo_threads = (cpu_threads / 2).max(2);

        let mode = settings.engine_mode.as_str();
        let wants_turbo = matches!(mode, "pro_hybrid" | "whisper_turbo");
        let wants_legacy_whisper = mode == "whisper" && paths.has_base_whisper_models();

        // Load FastConformer-CTC INT8 (instant streaming + Prefix Beam Search) for fastconformer, pro_hybrid, and whisper_turbo partial previews
        if !wants_legacy_whisper && paths.has_fastconformer_models() {
            let fc = FastConformerEngine::load(paths)?;
            eprintln!(
                "[AI] Level-1 Arabic FastConformer-CTC INT8 (Beam Search + Hotwords) loaded on CPU ({} threads)",
                fc.num_threads
            );
            fastconformer = Some(fc);
        }

        // Load Level-2 Whisper Large-v3-Turbo (809M INT8, 128-mel) when requested & available on disk
        if wants_turbo && paths.has_turbo_whisper_models() {
            match WhisperRecognizer::new(
                &paths.whisper_turbo_encoder.to_string_lossy(),
                &paths.whisper_turbo_decoder.to_string_lossy(),
                &paths.whisper_turbo_tokens.to_string_lossy(),
                "ar",
                "cpu",
                turbo_threads,
                100,
                128,
            ) {
                Ok(turbo) => {
                    eprintln!(
                        "[AI] Level-2 Whisper Large-v3-Turbo INT8 (809M, 128-mel) loaded on CPU ({turbo_threads} threads)"
                    );
                    whisper_turbo = Some(Arc::new(Mutex::new(turbo)));
                }
                Err(err) => {
                    eprintln!("[AI] Whisper Large-v3-Turbo load failed ({err}), falling back to FastConformer");
                }
            }
        }

        if wants_legacy_whisper || (fastconformer.is_none() && whisper_turbo.is_none()) {
            if paths.has_base_whisper_models() {
                let rec = WhisperRecognizer::new(
                    &paths.whisper_base_encoder.to_string_lossy(),
                    &paths.whisper_base_decoder.to_string_lossy(),
                    &paths.whisper_base_tokens.to_string_lossy(),
                    "ar",
                    "cpu",
                    cpu_threads,
                    100,
                    80,
                )?;
                whisper_fallback = Some(rec);
                active_engine = "whisper".to_string();
            } else {
                return Err(anyhow!(
                    "ملفات نماذج التعرف الصوتي غير موجودة في مجلد models/"
                ));
            }
        } else if mode == "whisper_turbo" && whisper_turbo.is_some() {
            active_engine = "whisper_turbo".to_string();
        } else if mode == "pro_hybrid" && whisper_turbo.is_some() && fastconformer.is_some() {
            active_engine = "pro_hybrid".to_string();
        } else if fastconformer.is_some() {
            active_engine = "fastconformer".to_string();
        } else {
            active_engine = "whisper_turbo".to_string();
        }

        let denoiser = if paths.gtcrn_model.exists() {
            match GtcrnDenoiser::new(&paths.gtcrn_model.to_string_lossy(), 1) {
                Ok(d) => {
                    eprintln!("[AI] GTCRN real-time speech denoiser loaded (CPU)");
                    Some(d)
                }
                Err(err) => {
                    eprintln!("[AI] GTCRN denoiser unavailable: {err}");
                    None
                }
            }
        } else {
            None
        };

        let redimnet = if paths.has_redimnet_model() {
            match ReDimNetSpeakerVerifier::load(paths) {
                Ok(sv) => {
                    eprintln!("[AI] ReDimNet2-B3 speaker verification loaded (CPU)");
                    Some(sv)
                }
                Err(err) => {
                    eprintln!("[AI] ReDimNet2 unavailable ({err}), falling back to CAM++");
                    None
                }
            }
        } else {
            None
        };

        let legacy_speaker = if redimnet.is_none() && paths.speaker_model.exists() {
            EmbeddingExtractor::new(&paths.speaker_model.to_string_lossy(), 2).ok()
        } else {
            None
        };

        Ok(Self {
            fastconformer,
            whisper_turbo,
            whisper_fallback,
            denoiser,
            redimnet,
            legacy_speaker,
            active_engine,
            execution_provider,
        })
    }

    /// Preprocesses audio with 80Hz High-Pass + Whisper-lifting AGC + optional GTCRN denoising.
    pub fn enhance_audio(&mut self, samples_16k: &[f32], use_denoiser: bool) -> Vec<f32> {
        let pre = preprocess_audio_for_speech(samples_16k);
        if use_denoiser {
            if let Some(den) = self.denoiser.as_mut() {
                return den.denoise(&pre);
            }
        }
        pre
    }

    /// Primary instant recognition via FastConformer-CTC with CTC Prefix Beam Search & Hotword Boosting.
    pub fn transcribe_universal(
        &mut self,
        clean_samples_16k: &[f32],
        hotwords: &[String],
    ) -> FastConformerResult {
        if let Some(fc) = self.fastconformer.as_mut() {
            if let Ok(res) = fc.transcribe_with_hotwords(clean_samples_16k, hotwords) {
                return res;
            }
        }
        if let Some((text, latency_ms)) = self.transcribe_turbo_verifier(clean_samples_16k) {
            return FastConformerResult {
                text,
                words: Vec::new(),
                mean_confidence: 0.90,
                latency_ms,
                frames: 0,
                vocab_size: 0,
                log_probs: Vec::new(),
                greedy_avg_lp: -0.3,
            };
        }
        if let Some(w) = self.whisper_fallback.as_mut() {
            let t0 = std::time::Instant::now();
            let text = w.transcribe(16000, clean_samples_16k);
            return FastConformerResult {
                text,
                words: Vec::new(),
                mean_confidence: 0.85,
                latency_ms: t0.elapsed().as_millis() as u64,
                frames: 0,
                vocab_size: 0,
                log_probs: Vec::new(),
                greedy_avg_lp: -0.5,
            };
        }
        FastConformerResult {
            text: String::new(),
            words: Vec::new(),
            mean_confidence: 0.0,
            latency_ms: 0,
            frames: 0,
            vocab_size: 0,
            log_probs: Vec::new(),
            greedy_avg_lp: -10.0,
        }
    }

    /// Level-2 Deep Arabic Language Model verifier using Whisper Large-v3-Turbo (809M INT8, 128-mel).
    pub fn transcribe_turbo_verifier(&mut self, clean_samples_16k: &[f32]) -> Option<(String, u64)> {
        let turbo = self.whisper_turbo.as_ref()?;
        let t0 = std::time::Instant::now();
        let text = turbo.lock().transcribe(16000, clean_samples_16k);
        Some((text, t0.elapsed().as_millis() as u64))
    }

    /// Live counting needs word timings, which only the FastConformer engine provides.
    pub fn supports_live_counting(&self) -> bool {
        self.fastconformer.is_some()
    }

    pub fn has_turbo_verifier(&self) -> bool {
        self.whisper_turbo.is_some()
    }

    pub fn score_phrase_ctc_llr(&self, res: &FastConformerResult, phrase: &str) -> f32 {
        self.fastconformer
            .as_ref()
            .map(|fc| fc.score_phrase_ctc_llr(res, phrase))
            .unwrap_or(-10.0)
    }

    pub fn extract_speaker_embedding(&mut self, samples_16k: &[f32]) -> Option<Vec<f32>> {
        if let Some(sv) = self.redimnet.as_mut() {
            return sv.extract_embedding(samples_16k);
        }
        let extractor = self.legacy_speaker.as_mut()?;
        let mut emb = extractor.compute(samples_16k, 16000)?;
        l2_normalize_in_place(&mut emb);
        Some(emb)
    }

    pub fn verify_speaker_prototypes(
        &self,
        utterance_emb: &[f32],
        prototypes: &[Vec<f32>],
    ) -> (f32, f32) {
        if let Some(sv) = self.redimnet.as_ref() {
            return sv.verify_against_prototypes(utterance_emb, prototypes);
        }
        let best = prototypes
            .iter()
            .filter(|p| p.len() == utterance_emb.len())
            .map(|p| cosine_similarity(utterance_emb, p))
            .fold(0.0f32, f32::max);
        (best, 0.0)
    }

    pub fn speaker_embedding_dim(&self) -> usize {
        if self.redimnet.is_some() {
            192
        } else {
            512
        }
    }
}

pub fn build_vad(paths: &AppPaths, settings: &AppSettings) -> Result<SileroVad> {
    let min_silence = (settings.vad_min_silence_ms.clamp(120, 1000) as f32) / 1000.0;
    let thr = settings.vad_threshold.clamp(0.15, 0.85);

    if paths.ten_vad_model.exists() {
        match SileroVad::new_ten_vad(
            &paths.ten_vad_model.to_string_lossy(),
            thr,
            min_silence,
            0.16,
            30.0,
            60.0,
        ) {
            Ok(vad) => {
                eprintln!("[AUDIO] TEN-VAD active (16ms ultra-low-latency frames)");
                return Ok(vad);
            }
            Err(err) => {
                eprintln!("[AUDIO] TEN-VAD fallback to Silero VAD: {err}");
            }
        }
    }

    if !paths.vad_model.exists() {
        return Err(anyhow!(
            "ملف VAD غير موجود في models/vad (ten-vad.onnx أو silero_vad.onnx)"
        ));
    }
    SileroVad::new(
        &paths.vad_model.to_string_lossy(),
        thr,
        min_silence,
        0.18,
        30.0,
        60.0,
    )
}

pub fn l2_normalize_in_place(vec: &mut [f32]) {
    let norm_sq: f64 = vec.iter().map(|&v| (v as f64) * (v as f64)).sum();
    if norm_sq > 1e-12 {
        let inv = (1.0 / norm_sq.sqrt()) as f32;
        for v in vec.iter_mut() {
            *v *= inv;
        }
    }
}

pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let dot: f64 = a
        .iter()
        .zip(b.iter())
        .map(|(&x, &y)| (x as f64) * (y as f64))
        .sum();
    dot as f32
}

pub fn compute_rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f64 = samples.iter().map(|&s| (s as f64) * (s as f64)).sum();
    (sum_sq / samples.len() as f64).sqrt() as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    fn read_pcm16_wav(path: &Path) -> Vec<f32> {
        let bytes = fs::read(path).expect("read wav");
        let mut pos = 12usize;
        while pos + 8 <= bytes.len() {
            let chunk_id = &bytes[pos..pos + 4];
            let chunk_size = u32::from_le_bytes([
                bytes[pos + 4],
                bytes[pos + 5],
                bytes[pos + 6],
                bytes[pos + 7],
            ]) as usize;
            if chunk_id == b"data" {
                let data = &bytes[pos + 8..(pos + 8 + chunk_size).min(bytes.len())];
                return data
                    .chunks_exact(2)
                    .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)
                    .collect();
            }
            pos += 8 + chunk_size + (chunk_size % 2);
        }
        Vec::new()
    }

    #[test]
    fn pro_hybrid_whisper_turbo_verifies_arabic_on_cpu() {
        let paths = AppPaths::discover();
        if !paths.has_turbo_whisper_models() || !paths.has_fastconformer_models() {
            return;
        }
        let mut settings = AppSettings::default();
        settings.engine_mode = "pro_hybrid".to_string();
        let mut eng = AiEngine::load(&paths, &settings).expect("load pro_hybrid AiEngine");
        assert_eq!(eng.active_engine, "pro_hybrid");
        assert!(eng.has_turbo_verifier());

        let clip = paths
            .project_root
            .join("training/segments/clips/astaghfirullah_001.wav");
        if clip.exists() {
            let wav = eng.enhance_audio(&read_pcm16_wav(&clip), true);
            let (text, ms) = eng
                .transcribe_turbo_verifier(&wav)
                .expect("whisper turbo transcribe");
            println!("[WHISPER-TURBO-PRO CPU] astaghfirullah_001 => '{text}' ({ms}ms)");
            assert!(
                text.contains("أستغفر") || text.contains("استغفر"),
                "Expected Arabic astaghfirullah from Whisper Large-v3-Turbo, got: '{text}'"
            );
        }
    }
}
