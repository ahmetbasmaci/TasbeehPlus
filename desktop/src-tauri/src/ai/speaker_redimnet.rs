use std::fs;

use anyhow::{anyhow, Result};
use ort::session::builder::GraphOptimizationLevel;
use ort::session::Session;
use ort::value::Tensor;

use crate::ai::engine::{cosine_similarity, l2_normalize_in_place};
use crate::ai::fastconformer::init_ort_runtime;
use crate::config::AppPaths;

const MIN_SAMPLES_16K: usize = 9_600; // 0.6s minimum pad for ReDimNet2
const EMB_DIM: usize = 192;

pub struct ReDimNetSpeakerVerifier {
    session: Session,
    input_name: String,
    imposter_cohort: Vec<Vec<f32>>,
}

impl ReDimNetSpeakerVerifier {
    pub fn load(paths: &AppPaths) -> Result<Self> {
        init_ort_runtime(paths)?;

        let mut builder = Session::builder()
            .map_err(|e| anyhow!("ReDimNet session builder error: {e}"))?
            .with_optimization_level(GraphOptimizationLevel::Level3)
            .map_err(|e| anyhow!("ReDimNet opt level error: {e}"))?
            .with_intra_threads(2)
            .map_err(|e| anyhow!("ReDimNet threads error: {e}"))?
            .with_inter_threads(1)
            .map_err(|e| anyhow!("ReDimNet inter threads error: {e}"))?;
        if let Ok(no_spin) = builder.clone().with_config_entry("session.intra_op.allow_spinning", "0") {
            builder = no_spin;
        }
        let session = builder
            .commit_from_file(&paths.redimnet_model)
            .map_err(|e| {
                anyhow!(
                    "Failed to load ReDimNet2 ONNX {}: {e}",
                    paths.redimnet_model.display()
                )
            })?;

        let input_name = session
            .inputs
            .first()
            .map(|i| i.name.clone())
            .unwrap_or_else(|| "wav".to_string());

        let mut imposter_cohort = Vec::new();
        if let Ok(bytes) = fs::read(&paths.imposter_cohort_bin) {
            let floats: Vec<f32> = bytes
                .chunks_exact(4)
                .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                .collect();
            for chunk in floats.chunks_exact(EMB_DIM) {
                let mut v = chunk.to_vec();
                l2_normalize_in_place(&mut v);
                imposter_cohort.push(v);
            }
        }

        Ok(Self {
            session,
            input_name,
            imposter_cohort,
        })
    }

    pub fn extract_embedding(&mut self, samples_16k: &[f32]) -> Option<Vec<f32>> {
        if samples_16k.len() < 3200 {
            return None;
        }
        // Cap to 4.5s max for fast CPU inference (~90-140ms) and pad short clips to 0.6s
        let slice = if samples_16k.len() > 72_000 {
            &samples_16k[samples_16k.len() - 72_000..]
        } else {
            samples_16k
        };
        let mut buf = slice.to_vec();
        if buf.len() < MIN_SAMPLES_16K {
            buf.resize(MIN_SAMPLES_16K, 0.0);
        }
        let n = buf.len();
        let tensor = Tensor::<f32>::from_array(([1usize, n], buf)).ok()?;
        let outputs = self
            .session
            .run(ort::inputs![self.input_name.as_str() => tensor])
            .ok()?;
        let (_, data) = outputs[0].try_extract_tensor::<f32>().ok()?;
        if data.is_empty() {
            return None;
        }
        let mut emb = data.to_vec();
        l2_normalize_in_place(&mut emb);
        Some(emb)
    }

    /// Computes multi-prototype similarity + cohort-calibrated margin so short/whispered
    /// utterances from the enrolled user pass reliably while imposters/TV stay blocked.
    pub fn verify_against_prototypes(
        &self,
        utterance_emb: &[f32],
        prototypes: &[Vec<f32>],
    ) -> (f32, f32) {
        if utterance_emb.is_empty() || prototypes.is_empty() {
            return (1.0, 3.0);
        }
        let best_sim = prototypes
            .iter()
            .filter(|p| p.len() == utterance_emb.len())
            .map(|p| cosine_similarity(utterance_emb, p))
            .fold(f32::NEG_INFINITY, f32::max);

        if !best_sim.is_finite() {
            return (1.0, 3.0);
        }

        if self.imposter_cohort.is_empty() {
            return (best_sim, 0.0);
        }

        let mut sum = 0.0f32;
        let mut sims = Vec::with_capacity(self.imposter_cohort.len());
        for imp in &self.imposter_cohort {
            if imp.len() == utterance_emb.len() {
                let s = cosine_similarity(utterance_emb, imp);
                sum += s;
                sims.push(s);
            }
        }
        if sims.is_empty() {
            return (best_sim, 0.0);
        }
        let mean = sum / sims.len() as f32;
        let var = sims.iter().map(|&s| (s - mean) * (s - mean)).sum::<f32>() / sims.len() as f32;
        let std = var.sqrt().max(0.06);
        let z_score = (best_sim - mean) / std;
        (best_sim, z_score)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn redimnet2_cpu_separates_same_speaker_from_imposter() {
        let paths = AppPaths::discover();
        if !paths.has_redimnet_model() {
            return;
        }
        let mut sv = ReDimNetSpeakerVerifier::load(&paths).expect("load ReDimNet2");
        let p1 = paths.project_root.join("training/segments/clips/astaghfirullah_001.wav");
        let p2 = paths.project_root.join("training/segments/clips/la_ilaha_illa_allah_001.wav");
        let imp = paths.project_root.join("training/external_data/general_arabic/masc_002658.wav");
        if !(p1.exists() && p2.exists() && imp.exists()) {
            return;
        }
        let e1 = sv.extract_embedding(&read_pcm16_wav(&p1)).expect("e1");
        let e2 = sv.extract_embedding(&read_pcm16_wav(&p2)).expect("e2");
        let ei = sv.extract_embedding(&read_pcm16_wav(&imp)).expect("ei");

        let (same_sim, same_z) = sv.verify_against_prototypes(&e2, &[e1.clone()]);
        let (imp_sim, imp_z) = sv.verify_against_prototypes(&ei, &[e1]);
        println!(
            "[REDIMNET2-CPU] same_sim={same_sim:.3} (z={same_z:.2}) | imp_sim={imp_sim:.3} (z={imp_z:.2})"
        );
        assert!(same_sim > imp_sim + 0.20, "Expected strong speaker separation");
    }
}
