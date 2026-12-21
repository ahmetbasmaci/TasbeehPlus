use std::time::Instant;

use anyhow::{anyhow, Result};

use crate::ai::dhikr_classifier::{ClassificationResult, DhikrClassifier};
use crate::ai::sherpa_ffi::{EmbeddingExtractor, SileroVad, WhisperRecognizer};
use crate::config::AppPaths;
use crate::domain::AppSettings;

pub struct AiEngine {
    pub whisper: WhisperRecognizer,
    pub classifier: Option<DhikrClassifier>,
    pub speaker: Option<EmbeddingExtractor>,
    pub active_engine: String,
    pub execution_provider: String,
}

impl AiEngine {
    pub fn load(paths: &AppPaths, settings: &AppSettings) -> Result<Self> {
        let prefer_turbo = settings.engine_mode == "turbo" && paths.has_turbo_models();
        let (encoder, decoder, tokens, engine_label) = if prefer_turbo {
            (
                &paths.whisper_turbo_encoder,
                &paths.whisper_turbo_decoder,
                &paths.whisper_turbo_tokens,
                "turbo".to_string(),
            )
        } else if paths.has_gpu_base_models() {
            (
                &paths.whisper_gpu_encoder,
                &paths.whisper_gpu_decoder,
                &paths.whisper_gpu_tokens,
                "base".to_string(),
            )
        } else if paths.has_base_models() {
            (
                &paths.whisper_base_encoder,
                &paths.whisper_base_decoder,
                &paths.whisper_base_tokens,
                "base".to_string(),
            )
        } else {
            return Err(anyhow!(
                "ملفات نموذج Whisper غير موجودة في models/whisper-gpu أو models/whisper أو models/whisper-turbo"
            ));
        };

        let cpu_threads = std::thread::available_parallelism()
            .map(|n| (n.get().min(8) as i32).max(2))
            .unwrap_or(4);

        let enc_str = encoder.to_string_lossy();
        let dec_str = decoder.to_string_lossy();
        let tok_str = tokens.to_string_lossy();

        // Try CUDA 12 GPU first (RTX 3050 -> ~120-200ms!), fall back cleanly to multi-threaded CPU
        let (whisper, execution_provider) = match WhisperRecognizer::new(
            &enc_str,
            &dec_str,
            &tok_str,
            "ar",
            "cuda",
            cpu_threads,
            100,
        ) {
            Ok(rec) => (rec, "cuda".to_string()),
            Err(cuda_err) => {
                eprintln!("[AI] CUDA init unavailable ({cuda_err}), falling back to CPU");
                let rec = WhisperRecognizer::new(
                    &enc_str,
                    &dec_str,
                    &tok_str,
                    "ar",
                    "cpu",
                    cpu_threads,
                    100,
                )?;
                (rec, "cpu".to_string())
            }
        };

        let speaker = if paths.speaker_model.exists() {
            EmbeddingExtractor::new(&paths.speaker_model.to_string_lossy(), 2).ok()
        } else {
            None
        };

        let classifier = if paths.has_classifier_models() {
            match DhikrClassifier::load(paths) {
                Ok(clf) => {
                    eprintln!(
                        "[AI] Closed-set acoustic dhikr classifier loaded (provider={})",
                        clf.provider
                    );
                    Some(clf)
                }
                Err(err) => {
                    eprintln!("[AI] Closed-set classifier unavailable ({err}), using Whisper only");
                    None
                }
            }
        } else {
            None
        };

        Ok(Self {
            whisper,
            classifier,
            speaker,
            active_engine: engine_label,
            execution_provider,
        })
    }

    pub fn transcribe(&mut self, samples_16k: &[f32]) -> (String, u64) {
        let start = Instant::now();
        let text = self.whisper.transcribe(16000, samples_16k);
        let elapsed_ms = start.elapsed().as_millis() as u64;
        (text, elapsed_ms)
    }

    pub fn classify_dhikr(&mut self, samples_16k: &[f32]) -> Option<ClassificationResult> {
        let clf = self.classifier.as_mut()?;
        clf.classify(samples_16k).ok()
    }

    pub fn extract_dhikr_prototype(&mut self, samples_16k: &[f32]) -> Option<Vec<f32>> {
        let clf = self.classifier.as_mut()?;
        clf.extract_prototype_embedding(samples_16k).ok()
    }

    pub fn classifier_knows_key(&self, key: &str) -> bool {
        self.classifier
            .as_ref()
            .map(|c| c.knows_dhikr_key(key))
            .unwrap_or(false)
    }

    pub fn extract_embedding(&mut self, samples_16k: &[f32]) -> Option<Vec<f32>> {
        let extractor = self.speaker.as_mut()?;
        let mut emb = extractor.compute(samples_16k, 16000)?;
        l2_normalize_in_place(&mut emb);
        Some(emb)
    }
}

pub fn build_silero_vad(paths: &AppPaths, settings: &AppSettings) -> Result<SileroVad> {
    if !paths.vad_model.exists() {
        return Err(anyhow!(
            "ملف Silero VAD غير موجود: {}",
            paths.vad_model.display()
        ));
    }
    let min_silence = (settings.vad_min_silence_ms.clamp(120, 1000) as f32) / 1000.0;
    SileroVad::new(
        &paths.vad_model.to_string_lossy(),
        settings.vad_threshold.clamp(0.10, 0.85),
        min_silence,
        0.18,
        12.0,
        30.0,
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
