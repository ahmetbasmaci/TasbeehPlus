use std::collections::HashSet;
use std::f32::consts::PI;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use anyhow::{anyhow, Context, Result};
use ort::execution_providers::CUDAExecutionProvider;
use ort::session::builder::GraphOptimizationLevel;
use ort::session::Session;
use ort::value::Tensor;
use rustfft::{num_complex::Complex32, Fft, FftPlanner};
use serde::Deserialize;

use crate::config::AppPaths;

const SAMPLE_RATE: usize = 16_000;
const N_FFT: usize = 400;
const HOP_LENGTH: usize = 160;
const N_FREQ_BINS: usize = N_FFT / 2 + 1; // 201
const N_MELS: usize = 80;
const N_SAMPLES_30S: usize = SAMPLE_RATE * 30; // 480_000
const N_MEL_FRAMES: usize = 3_000;
const N_ENC_FRAMES: usize = 1_500;
const ENC_DIM: usize = 512;
const FEAT_DIM: usize = ENC_DIM * 8; // 4096

#[derive(Debug, Clone, Deserialize)]
struct ClassifierMeta {
    classes: Vec<String>,
    default_threshold: f32,
}

#[derive(Debug, Clone)]
pub struct ClassificationResult {
    pub top_dhikr_key: Option<String>,
    pub top_dhikr_prob: f32,
    pub not_dhikr_prob: f32,
    pub feature_vec: Vec<f32>,
    pub latency_ms: u64,
}

pub struct DhikrClassifier {
    encoder_session: Session,
    classifier_session: Session,
    mel_filters: Vec<f32>, // [80 * 201] row-major
    hann_window: Vec<f32>, // [400]
    fft: Arc<dyn Fft<f32>>,
    classes: Vec<String>,
    known_dhikr_keys: HashSet<String>,
    default_threshold: f32,
    pub provider: String,
}

impl DhikrClassifier {
    pub fn load(paths: &AppPaths) -> Result<Self> {
        // Dynamically initialize ONNX Runtime from the exact CUDA 12 DLL bundled alongside Sherpa-ONNX
        let dll_candidates = [
            paths.sherpa_lib_dir.join("onnxruntime.dll"),
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.join("onnxruntime.dll")))
                .unwrap_or_default(),
        ];

        let ort_dll = dll_candidates
            .iter()
            .find(|p| !p.as_os_str().is_empty() && p.exists())
            .ok_or_else(|| anyhow!("لم يتم العثور على onnxruntime.dll"))?;

        let _ = ort::init_from(ort_dll.to_string_lossy().as_ref()).commit();

        let meta_raw = fs::read_to_string(&paths.classifier_meta)
            .with_context(|| format!("Failed to read {}", paths.classifier_meta.display()))?;
        let meta: ClassifierMeta = serde_json::from_str(&meta_raw)?;

        let mel_bytes = fs::read(&paths.mel_filters_bin)
            .with_context(|| format!("Failed to read {}", paths.mel_filters_bin.display()))?;
        if mel_bytes.len() != N_MELS * N_FREQ_BINS * 4 {
            return Err(anyhow!(
                "Invalid mel_filters_80.bin byte size: {}",
                mel_bytes.len()
            ));
        }
        let mel_filters: Vec<f32> = mel_bytes
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect();

        let encoder_path = if paths.whisper_gpu_encoder.exists() {
            &paths.whisper_gpu_encoder
        } else {
            &paths.whisper_base_encoder
        };

        let (encoder_session, provider) = build_session(encoder_path, true)?;
        let (classifier_session, _) = build_session(&paths.classifier_model, false)?;

        // Periodic Hann window matching torch.hann_window(400)
        let hann_window: Vec<f32> = (0..N_FFT)
            .map(|n| 0.5 * (1.0 - (2.0 * PI * n as f32 / N_FFT as f32).cos()))
            .collect();

        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(N_FFT);

        let known_dhikr_keys: HashSet<String> = meta
            .classes
            .iter()
            .skip(1) // index 0 is "not_dhikr"
            .cloned()
            .collect();

        Ok(Self {
            encoder_session,
            classifier_session,
            mel_filters,
            hann_window,
            fft,
            classes: meta.classes,
            known_dhikr_keys,
            default_threshold: meta.default_threshold.clamp(0.50, 0.95),
            provider,
        })
    }

    pub fn knows_dhikr_key(&self, key: &str) -> bool {
        self.known_dhikr_keys.contains(key)
    }

    pub fn default_threshold(&self) -> f32 {
        self.default_threshold
    }

    pub fn classify(&mut self, samples_16k: &[f32]) -> Result<ClassificationResult> {
        let start = Instant::now();
        if samples_16k.len() < 1600 {
            return Ok(ClassificationResult {
                top_dhikr_key: None,
                top_dhikr_prob: 0.0,
                not_dhikr_prob: 1.0,
                feature_vec: Vec::new(),
                latency_ms: 0,
            });
        }

        // 1-3. Run Whisper encoder ONCE and compute active-frame 4096-dim cross-KV features
        let features = self.extract_raw_features(samples_16k)?;

        // Prepare L2-normalized acoustic prototype vector (zero extra encoder cost!)
        let mut norm_vec = features.clone();
        l2_normalize(&mut norm_vec);

        // 4. Run tiny closed-set MLP classifier
        let feat_tensor = Tensor::<f32>::from_array(([1usize, FEAT_DIM], features))
            .map_err(|e| anyhow!("feature tensor error: {e}"))?;
        let cls_outputs = self
            .classifier_session
            .run(ort::inputs!["features" => feat_tensor])
            .map_err(|e| anyhow!("classifier run error: {e}"))?;

        let (_, logits) = cls_outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| anyhow!("extract logits error: {e}"))?;

        let probs = softmax(logits);
        let not_dhikr_prob = probs.first().copied().unwrap_or(1.0);

        let mut best_idx: Option<usize> = None;
        let mut best_prob = 0.0f32;
        for (idx, &p) in probs.iter().enumerate().skip(1) {
            if p > best_prob {
                best_prob = p;
                best_idx = Some(idx);
            }
        }

        let top_dhikr_key = best_idx.and_then(|i| self.classes.get(i).cloned());

        Ok(ClassificationResult {
            top_dhikr_key,
            top_dhikr_prob: best_prob,
            not_dhikr_prob,
            feature_vec: norm_vec,
            latency_ms: start.elapsed().as_millis() as u64,
        })
    }

    /// Extracts an L2-normalized 4096-dim Whisper encoder cross-KV prototype embedding
    /// for enrolling custom user dhikrs (few-shot instant learning without retraining).
    pub fn extract_prototype_embedding(&mut self, samples_16k: &[f32]) -> Result<Vec<f32>> {
        let mut feat = self.extract_raw_features(samples_16k)?;
        l2_normalize(&mut feat);
        Ok(feat)
    }

    fn extract_raw_features(&mut self, samples_16k: &[f32]) -> Result<Vec<f32>> {
        // 1. Exact OpenAI Whisper 80-mel log-spectrogram [1, 80, 3000]
        let mel = self.compute_whisper_log_mel(samples_16k);
        let mel_tensor = Tensor::<f32>::from_array(([1usize, N_MELS, N_MEL_FRAMES], mel))
            .map_err(|e| anyhow!("mel tensor error: {e}"))?;

        // 2. Run Whisper encoder ONCE -> extract cross_k & cross_v
        let enc_outputs = self
            .encoder_session
            .run(ort::inputs!["mel" => mel_tensor])
            .map_err(|e| anyhow!("encoder run error: {e}"))?;

        let (k_shape, k_data) = enc_outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| anyhow!("extract cross_k error: {e}"))?;
        let (v_shape, v_data) = enc_outputs[1]
            .try_extract_tensor::<f32>()
            .map_err(|e| anyhow!("extract cross_v error: {e}"))?;

        // Expected shape: [6, 1, T_enc, 512]
        let t_enc = if k_shape.len() >= 3 {
            (k_shape[2] as usize).min(N_ENC_FRAMES)
        } else {
            N_ENC_FRAMES
        };
        let dim = if k_shape.len() >= 4 {
            k_shape[3] as usize
        } else {
            ENC_DIM
        };
        if dim != ENC_DIM || k_data.len() < 6 * t_enc * ENC_DIM || v_data.len() < 6 * t_enc * ENC_DIM
        {
            return Err(anyhow!(
                "Unexpected encoder output shape: k={k_shape:?}, v={v_shape:?}"
            ));
        }

        // Active speech frames (matching Python: max(8, min(1500, ceil(secs * 50) + 4)))
        let audio_secs = (samples_16k.len() as f32 / SAMPLE_RATE as f32).min(30.0);
        let active_frames = ((audio_secs * 50.0).ceil() as usize + 4).clamp(8, t_enc);

        // 3. Pool active frames: [k5_mean, k5_std, k5_max, v5_mean, v5_std, v5_max, k3_mean, v3_mean]
        let layer_stride = t_enc * ENC_DIM;
        let k5 = &k_data[5 * layer_stride..5 * layer_stride + active_frames * ENC_DIM];
        let v5 = &v_data[5 * layer_stride..5 * layer_stride + active_frames * ENC_DIM];
        let k3 = &k_data[3 * layer_stride..3 * layer_stride + active_frames * ENC_DIM];
        let v3 = &v_data[3 * layer_stride..3 * layer_stride + active_frames * ENC_DIM];

        let mut features = vec![0.0f32; FEAT_DIM];
        pool_mean_std_max(k5, active_frames, &mut features[0..ENC_DIM * 3]);
        pool_mean_std_max(v5, active_frames, &mut features[ENC_DIM * 3..ENC_DIM * 6]);
        pool_mean_only(k3, active_frames, &mut features[ENC_DIM * 6..ENC_DIM * 7]);
        pool_mean_only(v3, active_frames, &mut features[ENC_DIM * 7..ENC_DIM * 8]);
        Ok(features)
    }

    /// Computes exact OpenAI Whisper log-mel spectrogram [80, 3000] flattened row-major.
    /// Fast path: skips FFT on the zero-padded silence tail beyond active speech samples.
    fn compute_whisper_log_mel(&self, samples_16k: &[f32]) -> Vec<f32> {
        let active_len = samples_16k.len().min(N_SAMPLES_30S);
        let half_fft = N_FFT / 2; // 200

        // Number of STFT frames that overlap at least one non-zero audio sample
        // Frame `f` reads padded indices [f*160 .. f*160 + 400], which corresponds to
        // unpadded sample indices [f*160 - 200 .. f*160 + 200).
        let active_stft_frames = ((active_len + half_fft + HOP_LENGTH - 1) / HOP_LENGTH + 1)
            .min(N_MEL_FRAMES);

        let mut log_spec = vec![-10.0f32; N_MELS * N_MEL_FRAMES];
        let mut fft_buf = vec![Complex32::new(0.0, 0.0); N_FFT];
        let mut mag_sq = vec![0.0f32; N_FREQ_BINS];
        let mut global_max = -10.0f32;

        for frame in 0..active_stft_frames {
            let center = (frame * HOP_LENGTH) as isize;
            for n in 0..N_FFT {
                let raw_idx = center + n as isize - half_fft as isize;
                let sample = sample_reflect_padded(samples_16k, active_len, raw_idx);
                fft_buf[n] = Complex32::new(sample * self.hann_window[n], 0.0);
            }

            self.fft.process(&mut fft_buf);

            for k in 0..N_FREQ_BINS {
                let c = fft_buf[k];
                mag_sq[k] = c.re * c.re + c.im * c.im;
            }

            for m in 0..N_MELS {
                let filter_row = &self.mel_filters[m * N_FREQ_BINS..(m + 1) * N_FREQ_BINS];
                let mut dot = 0.0f32;
                for k in 0..N_FREQ_BINS {
                    dot += filter_row[k] * mag_sq[k];
                }
                let val = dot.max(1e-10).log10();
                if val > global_max {
                    global_max = val;
                }
                log_spec[m * N_MEL_FRAMES + frame] = val;
            }
        }

        let floor = global_max - 8.0;
        let silent_norm = ((-10.0f32).max(floor) + 4.0) / 4.0;

        for m in 0..N_MELS {
            let row_start = m * N_MEL_FRAMES;
            for f in 0..active_stft_frames {
                let v = log_spec[row_start + f].max(floor);
                log_spec[row_start + f] = (v + 4.0) / 4.0;
            }
            if active_stft_frames < N_MEL_FRAMES {
                log_spec[row_start + active_stft_frames..row_start + N_MEL_FRAMES]
                    .fill(silent_norm);
            }
        }

        log_spec
    }
}

#[inline]
fn sample_reflect_padded(samples: &[f32], active_len: usize, idx: isize) -> f32 {
    if idx < 0 {
        // Reflect around 0 (torch.stft center=True, pad_mode='reflect')
        let mirrored = (-idx) as usize;
        if mirrored < active_len {
            samples[mirrored]
        } else {
            0.0
        }
    } else {
        let u = idx as usize;
        if u < active_len {
            samples[u]
        } else if u < N_SAMPLES_30S {
            0.0
        } else {
            // Reflect around N_SAMPLES_30S - 1 (always 0.0 for short clips)
            let mirrored = 2 * (N_SAMPLES_30S - 1) - u;
            if mirrored < active_len {
                samples[mirrored]
            } else {
                0.0
            }
        }
    }
}

fn build_session(model_path: &Path, prefer_cuda: bool) -> Result<(Session, String)> {
    if prefer_cuda {
        if let Ok(builder) = Session::builder() {
            if let Ok(builder) = builder.with_optimization_level(GraphOptimizationLevel::Level3) {
                if let Ok(builder) =
                    builder.with_execution_providers([CUDAExecutionProvider::default().build()])
                {
                    if let Ok(sess) = builder.commit_from_file(model_path) {
                        return Ok((sess, "cuda".to_string()));
                    }
                }
            }
        }
    }

    let threads = std::thread::available_parallelism()
        .map(|n| n.get().min(4).max(1))
        .unwrap_or(2);
    let sess = Session::builder()
        .map_err(|e| anyhow!("ORT session builder error: {e}"))?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(|e| anyhow!("ORT opt level error: {e}"))?
        .with_intra_threads(threads)
        .map_err(|e| anyhow!("ORT threads error: {e}"))?
        .commit_from_file(model_path)
        .map_err(|e| anyhow!("Failed to load ONNX model {}: {e}", model_path.display()))?;
    Ok((sess, "cpu".to_string()))
}

fn pool_mean_std_max(data: &[f32], frames: usize, out_3x: &mut [f32]) {
    let inv_n = 1.0 / frames.max(1) as f32;
    let (mean_out, rest) = out_3x.split_at_mut(ENC_DIM);
    let (std_out, max_out) = rest.split_at_mut(ENC_DIM);

    mean_out.fill(0.0);
    max_out.fill(f32::NEG_INFINITY);

    for f in 0..frames {
        let row = &data[f * ENC_DIM..(f + 1) * ENC_DIM];
        for d in 0..ENC_DIM {
            let v = row[d];
            mean_out[d] += v;
            if v > max_out[d] {
                max_out[d] = v;
            }
        }
    }
    for d in 0..ENC_DIM {
        mean_out[d] *= inv_n;
    }

    std_out.fill(0.0);
    for f in 0..frames {
        let row = &data[f * ENC_DIM..(f + 1) * ENC_DIM];
        for d in 0..ENC_DIM {
            let diff = row[d] - mean_out[d];
            std_out[d] += diff * diff;
        }
    }
    for d in 0..ENC_DIM {
        std_out[d] = (std_out[d] * inv_n).sqrt();
    }
}

fn pool_mean_only(data: &[f32], frames: usize, out: &mut [f32]) {
    let inv_n = 1.0 / frames.max(1) as f32;
    out.fill(0.0);
    for f in 0..frames {
        let row = &data[f * ENC_DIM..(f + 1) * ENC_DIM];
        for d in 0..ENC_DIM {
            out[d] += row[d];
        }
    }
    for d in 0..ENC_DIM {
        out[d] *= inv_n;
    }
}

fn l2_normalize(vec: &mut [f32]) {
    let norm_sq: f64 = vec.iter().map(|&v| (v as f64) * (v as f64)).sum();
    if norm_sq > 1e-12 {
        let inv = (1.0 / norm_sq.sqrt()) as f32;
        for v in vec.iter_mut() {
            *v *= inv;
        }
    }
}

fn softmax(logits: &[f32]) -> Vec<f32> {
    if logits.is_empty() {
        return Vec::new();
    }
    let max_val = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let mut exps: Vec<f32> = logits.iter().map(|&x| (x - max_val).exp()).collect();
    let sum: f32 = exps.iter().sum();
    if sum > 0.0 {
        for v in &mut exps {
            *v /= sum;
        }
    }
    exps
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_pcm16_wav(path: &Path) -> Vec<f32> {
        let bytes = fs::read(path).expect("read wav");
        // Find "data" chunk in RIFF WAV header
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
    fn classifies_real_arabic_dhikr_and_rejects_normal_speech() {
        let paths = AppPaths::discover();
        if !paths.has_classifier_models() {
            return;
        }
        let mut clf = DhikrClassifier::load(&paths).expect("load DhikrClassifier");
        let cases = [
            ("training/segments/clips/astaghfirullah_001.wav", Some("astaghfirullah")),
            ("training/segments/clips/la_ilaha_illa_allah_001.wav", Some("la_ilaha_illa_allah")),
            ("training/segments/clips/salat_ala_nabi_001.wav", Some("salat_ala_nabi")),
            ("training/external_data/general_arabic/masc_002658.wav", None),
        ];

        for (rel, expected) in cases {
            let wav_path = paths.project_root.join(rel);
            if !wav_path.exists() {
                continue;
            }
            let samples = read_pcm16_wav(&wav_path);
            let res = clf.classify(&samples).expect("classify");
            println!(
                "[RUST-CLF provider={}] {rel} -> top={:?} ({:.4}) not_dhikr={:.4} ({}ms)",
                clf.provider, res.top_dhikr_key, res.top_dhikr_prob, res.not_dhikr_prob, res.latency_ms
            );
            match expected {
                Some(exp_key) => {
                    assert_eq!(res.top_dhikr_key.as_deref(), Some(exp_key));
                    assert!(
                        res.top_dhikr_prob >= 0.85,
                        "Expected high prob for {rel}, got {}",
                        res.top_dhikr_prob
                    );
                }
                None => {
                    assert!(
                        res.not_dhikr_prob >= 0.80,
                        "Expected not_dhikr for {rel}, got not_dhikr={}",
                        res.not_dhikr_prob
                    );
                }
            }
        }
    }
}
