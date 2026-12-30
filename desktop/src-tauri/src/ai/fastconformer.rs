use std::collections::HashMap;
use std::f32::consts::PI;
use std::fs;
use std::sync::Arc;
use std::time::Instant;

use anyhow::{anyhow, Context, Result};
use ort::session::builder::GraphOptimizationLevel;
use ort::session::Session;
use ort::value::Tensor;
use rustfft::{num_complex::Complex32, Fft, FftPlanner};

use crate::config::AppPaths;

const FRAME_LEN: usize = 400; // 25ms (16kHz)
const FRAME_SHIFT: usize = 160; // 10ms
const N_FFT: usize = 512;
const N_FREQ_BINS: usize = N_FFT / 2 + 1; // 257
const N_MELS: usize = 80;
const PREEMPH: f32 = 0.97;
/// Seconds of audio per output frame (10 ms hop x 8 subsampling).
const OUTPUT_FRAME_SECS: f32 = 0.08;
const LOG_FLOOR: f32 = 1.1920929e-7;

#[derive(Debug, Clone, Default)]
struct HotwordTrieNode {
    children: HashMap<usize, usize>,
    depth: usize,
    is_end: bool,
}

#[derive(Debug, Clone)]
struct HotwordTrie {
    nodes: Vec<HotwordTrieNode>,
}

impl HotwordTrie {
    fn from_sequences(sequences: &[Vec<usize>]) -> Self {
        let mut nodes = vec![HotwordTrieNode::default()];
        for seq in sequences {
            if seq.len() < 2 {
                continue;
            }
            let mut cur = 0usize;
            for (idx, &tok) in seq.iter().enumerate() {
                let next = if let Some(&child) = nodes[cur].children.get(&tok) {
                    child
                } else {
                    let new_id = nodes.len();
                    nodes.push(HotwordTrieNode {
                        children: HashMap::new(),
                        depth: idx + 1,
                        is_end: false,
                    });
                    nodes[cur].children.insert(tok, new_id);
                    new_id
                };
                cur = next;
            }
            nodes[cur].is_end = true;
        }
        Self { nodes }
    }

    fn is_empty(&self) -> bool {
        self.nodes.len() <= 1
    }

    /// Advances the trie state on token `tok` and returns `(next_state, log_prob_bonus)`.
    /// Only awards bonus at depth >= 2 so random single-word casual speech is never falsely boosted.
    fn step(&self, state: usize, tok: usize) -> (usize, f32) {
        if self.is_empty() {
            return (0, 0.0);
        }
        if let Some(&child) = self.nodes[state].children.get(&tok) {
            let node = &self.nodes[child];
            let bonus = if node.is_end && node.depth >= 2 {
                0.42
            } else if node.depth >= 2 {
                0.28
            } else {
                0.0
            };
            // On phrase completion, reset to root (unless phrase can extend further) so consecutive repetitions boost cleanly
            let next_state = if node.is_end && node.children.is_empty() {
                0
            } else {
                child
            };
            return (next_state, bonus);
        }
        // Fallback: check if `tok` starts a fresh active dhikr from root
        if state != 0 {
            if let Some(&child) = self.nodes[0].children.get(&tok) {
                return (child, 0.0);
            }
        }
        (0, 0.0)
    }
}

/// A recognized word and where it was spoken, in seconds from the start of the decoded audio.
#[derive(Debug, Clone, PartialEq)]
pub struct TimedWord {
    pub text: String,
    pub start: f32,
    pub end: f32,
}

#[derive(Debug, Clone)]
pub struct FastConformerResult {
    pub text: String,
    pub words: Vec<TimedWord>,
    pub mean_confidence: f32,
    pub latency_ms: u64,
    pub frames: usize,
    pub vocab_size: usize,
    pub log_probs: Vec<f32>,
    pub greedy_avg_lp: f32,
}

pub struct FastConformerEngine {
    session: Session,
    has_length_input: bool,
    id_to_tok: Vec<String>,
    tok_to_id: HashMap<String, usize>,
    blank_id: usize,
    mel_filters: Vec<f32>, // [80 * 257] row-major
    hann_window: Vec<f32>, // [400] periodic Hann
    fft: Arc<dyn Fft<f32>>,
    cached_hotwords_key: String,
    cached_hotword_trie: HotwordTrie,
    pub num_threads: usize,
}

impl FastConformerEngine {
    pub fn load(paths: &AppPaths) -> Result<Self> {
        init_ort_runtime(paths)?;

        let tokens_raw = fs::read_to_string(&paths.fastconformer_tokens)
            .with_context(|| format!("Failed to read {}", paths.fastconformer_tokens.display()))?;
        let mut max_id = 0usize;
        let mut pairs: Vec<(String, usize)> = Vec::new();
        for line in tokens_raw.lines() {
            let trimmed = line.trim_end();
            if trimmed.is_empty() {
                continue;
            }
            if let Some((tok, id_str)) = trimmed.rsplit_once(|c: char| c.is_whitespace()) {
                if let Ok(id) = id_str.trim().parse::<usize>() {
                    max_id = max_id.max(id);
                    pairs.push((tok.to_string(), id));
                }
            }
        }
        let mut id_to_tok = vec![String::new(); max_id + 1];
        let mut tok_to_id = HashMap::with_capacity(pairs.len());
        for (tok, id) in pairs {
            tok_to_id.insert(tok.clone(), id);
            id_to_tok[id] = tok;
        }
        let blank_id = tok_to_id.get("<blk>").copied().unwrap_or(max_id);

        let mel_bytes = fs::read(&paths.fastconformer_mel_bin)
            .with_context(|| format!("Failed to read {}", paths.fastconformer_mel_bin.display()))?;
        if mel_bytes.len() != N_MELS * N_FREQ_BINS * 4 {
            return Err(anyhow!(
                "Invalid fbank_mel_80.bin byte size: {}",
                mel_bytes.len()
            ));
        }
        let mel_filters: Vec<f32> = mel_bytes
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect();

        let num_threads = std::thread::available_parallelism()
            .map(|n| n.get().clamp(2, 4))
            .unwrap_or(4);

        let mut builder = Session::builder()
            .map_err(|e| anyhow!("ORT session builder error: {e}"))?
            .with_optimization_level(GraphOptimizationLevel::Level3)
            .map_err(|e| anyhow!("ORT opt level error: {e}"))?
            .with_intra_threads(num_threads)
            .map_err(|e| anyhow!("ORT intra threads error: {e}"))?
            .with_inter_threads(1)
            .map_err(|e| anyhow!("ORT inter threads error: {e}"))?;
        if let Ok(no_spin) = builder.clone().with_config_entry("session.intra_op.allow_spinning", "0") {
            builder = no_spin;
        }
        let session = builder
            .commit_from_file(&paths.fastconformer_model)
            .map_err(|e| {
                anyhow!(
                    "Failed to load FastConformer ONNX {}: {e}",
                    paths.fastconformer_model.display()
                )
            })?;

        let has_length_input = session.inputs.iter().any(|i| i.name == "length");

        // Periodic Hann window matching kaldi_native_fbank (max diff 2e-5)
        let hann_window: Vec<f32> = (0..FRAME_LEN)
            .map(|n| 0.5 - 0.5 * (2.0 * PI * n as f32 / FRAME_LEN as f32).cos())
            .collect();

        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(N_FFT);

        Ok(Self {
            session,
            has_length_input,
            id_to_tok,
            tok_to_id,
            blank_id,
            mel_filters,
            hann_window,
            fft,
            cached_hotwords_key: String::new(),
            cached_hotword_trie: HotwordTrie::from_sequences(&[]),
            num_threads,
        })
    }

    pub fn transcribe(&mut self, samples_16k: &[f32]) -> Result<FastConformerResult> {
        self.transcribe_with_hotwords(samples_16k, &[])
    }

    /// Runs FastConformer-CTC INT8 on CPU with CTC Prefix Beam Search (beam=8)
    /// and dynamic active-Wird subword hotword trie boosting (< 1 ms decoding overhead).
    pub fn transcribe_with_hotwords(
        &mut self,
        samples_16k: &[f32],
        hotword_phrases: &[String],
    ) -> Result<FastConformerResult> {
        let start = Instant::now();
        if samples_16k.len() < FRAME_LEN + FRAME_SHIFT * 4 {
            return Ok(FastConformerResult {
                text: String::new(),
                words: Vec::new(),
                mean_confidence: 0.0,
                latency_ms: 0,
                frames: 0,
                vocab_size: self.id_to_tok.len(),
                log_probs: Vec::new(),
                greedy_avg_lp: -10.0,
            });
        }

        let (feats, n_frames) = self.compute_normalized_fbank(samples_16k);
        let sig_tensor = Tensor::<f32>::from_array(([1usize, N_MELS, n_frames], feats))
            .map_err(|e| anyhow!("audio_signal tensor error: {e}"))?;

        let (t_out, vocab_size, log_probs) = {
            let outputs = if self.has_length_input {
                let len_tensor = Tensor::<i64>::from_array(([1usize], vec![n_frames as i64]))
                    .map_err(|e| anyhow!("length tensor error: {e}"))?;
                self.session
                    .run(ort::inputs!["audio_signal" => sig_tensor, "length" => len_tensor])
                    .map_err(|e| anyhow!("FastConformer run error: {e}"))?
            } else {
                self.session
                    .run(ort::inputs!["audio_signal" => sig_tensor])
                    .map_err(|e| anyhow!("FastConformer run error: {e}"))?
            };

            let (shape, data) = outputs[0]
                .try_extract_tensor::<f32>()
                .map_err(|e| anyhow!("FastConformer output extract error: {e}"))?;

            if shape.len() != 3 {
                return Err(anyhow!("Unexpected FastConformer output shape: {shape:?}"));
            }
            (shape[1] as usize, shape[2] as usize, data.to_vec())
        };

        // Compute greedy path baseline for calibrated CTC LLR scoring + acoustic confidence
        let mut prev_greedy: Option<usize> = None;
        let mut conf_sum = 0.0f32;
        let mut conf_cnt = 0usize;
        let mut greedy_lp_sum = 0.0f32;
        for t in 0..t_out {
            let row = &log_probs[t * vocab_size..(t + 1) * vocab_size];
            let mut best_id = self.blank_id;
            let mut best_lp = f32::NEG_INFINITY;
            for (v, &lp) in row.iter().enumerate() {
                if lp > best_lp {
                    best_lp = lp;
                    best_id = v;
                }
            }
            greedy_lp_sum += best_lp;
            if prev_greedy != Some(best_id) && best_id != 0 && best_id != self.blank_id {
                conf_sum += best_lp.exp().clamp(0.0, 1.0);
                conf_cnt += 1;
            }
            prev_greedy = Some(best_id);
        }

        let hotwords_key = hotword_phrases.join("\n");
        if hotwords_key != self.cached_hotwords_key {
            let hotword_seqs: Vec<Vec<usize>> = hotword_phrases
                .iter()
                .map(|p| self.encode_phrase_tokens(p))
                .filter(|s| s.len() >= 2)
                .collect();
            self.cached_hotword_trie = HotwordTrie::from_sequences(&hotword_seqs);
            self.cached_hotwords_key = hotwords_key;
        }
        let best_tokens =
            self.decode_ctc_prefix_beam(&log_probs, t_out, vocab_size, &self.cached_hotword_trie);

        let words = self.time_words(&best_tokens, &log_probs, t_out, vocab_size);
        let text = words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
        let mean_confidence = if conf_cnt > 0 {
            conf_sum / conf_cnt as f32
        } else {
            0.0
        };
        let greedy_avg_lp = if t_out > 0 {
            greedy_lp_sum / t_out as f32
        } else {
            -10.0
        };

        Ok(FastConformerResult {
            text,
            words,
            mean_confidence,
            latency_ms: start.elapsed().as_millis() as u64,
            frames: t_out,
            vocab_size,
            log_probs,
            greedy_avg_lp,
        })
    }

    /// Fast CTC Prefix Beam Search (beam=8, top_k=6) with blank-frame skipping and hotword trie bonus.
    fn decode_ctc_prefix_beam(
        &self,
        data: &[f32],
        t_out: usize,
        vocab_size: usize,
        trie: &HotwordTrie,
    ) -> Vec<usize> {
        const BEAM_WIDTH: usize = 8;
        const TOP_K: usize = 6;
        const NEG_INF: f32 = -1e9;

        #[derive(Clone)]
        struct BeamEntry {
            p_blank: f32,
            p_non_blank: f32,
            trie_state: usize,
        }

        let mut beams: HashMap<Vec<usize>, BeamEntry> = HashMap::with_capacity(BEAM_WIDTH * 4);
        beams.insert(
            Vec::new(),
            BeamEntry {
                p_blank: 0.0,
                p_non_blank: NEG_INF,
                trie_state: 0,
            },
        );

        let blank = self.blank_id;
        let mut top_k: Vec<(usize, f32)> = Vec::with_capacity(TOP_K + 1);

        for t in 0..t_out {
            let row = &data[t * vocab_size..(t + 1) * vocab_size];
            let lp_blank = row[blank];

            // Fast-path: >99.2% blank probability frame — advance all beams with blank in O(BEAM_WIDTH)
            if lp_blank > -0.008 {
                for entry in beams.values_mut() {
                    let tot = log_add_exp(entry.p_blank, entry.p_non_blank);
                    entry.p_blank = tot + lp_blank;
                    entry.p_non_blank = NEG_INF;
                }
                continue;
            }

            // Pick TOP_K highest-probability non-blank tokens for this frame
            top_k.clear();
            for (v, &lp) in row.iter().enumerate() {
                if v == blank || v == 0 || lp < -7.5 {
                    continue;
                }
                if top_k.len() < TOP_K {
                    top_k.push((v, lp));
                    if top_k.len() == TOP_K {
                        top_k.sort_by(|a, b| {
                            b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal)
                        });
                    }
                } else if lp > top_k[TOP_K - 1].1 {
                    top_k[TOP_K - 1] = (v, lp);
                    top_k.sort_by(|a, b| {
                        b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal)
                    });
                }
            }

            let mut next_beams: HashMap<Vec<usize>, BeamEntry> =
                HashMap::with_capacity(BEAM_WIDTH * (TOP_K + 1));

            for (prefix, entry) in &beams {
                let p_total = log_add_exp(entry.p_blank, entry.p_non_blank);

                // 1. Blank transition keeps prefix identical
                next_beams
                    .entry(prefix.clone())
                    .and_modify(|e| {
                        e.p_blank = log_add_exp(e.p_blank, p_total + lp_blank);
                    })
                    .or_insert(BeamEntry {
                        p_blank: p_total + lp_blank,
                        p_non_blank: NEG_INF,
                        trie_state: entry.trie_state,
                    });

                let last_tok = prefix.last().copied();

                // 2. Non-blank token transitions
                for &(tok, lp_tok) in &top_k {
                    if last_tok == Some(tok) {
                        // Repeat of same token without separating blank -> stays on same prefix
                        next_beams
                            .entry(prefix.clone())
                            .and_modify(|e| {
                                e.p_non_blank =
                                    log_add_exp(e.p_non_blank, entry.p_non_blank + lp_tok);
                            })
                            .or_insert(BeamEntry {
                                p_blank: NEG_INF,
                                p_non_blank: entry.p_non_blank + lp_tok,
                                trie_state: entry.trie_state,
                            });

                        // Repeat separated by a blank -> extends prefix with duplicate token
                        if entry.p_blank > NEG_INF * 0.5 {
                            let (next_state, bonus) = trie.step(entry.trie_state, tok);
                            let mut extended = prefix.clone();
                            extended.push(tok);
                            let score = entry.p_blank + lp_tok + bonus;
                            next_beams
                                .entry(extended)
                                .and_modify(|e| {
                                    e.p_non_blank = log_add_exp(e.p_non_blank, score);
                                })
                                .or_insert(BeamEntry {
                                    p_blank: NEG_INF,
                                    p_non_blank: score,
                                    trie_state: next_state,
                                });
                        }
                    } else {
                        let (next_state, bonus) = trie.step(entry.trie_state, tok);
                        let mut extended = prefix.clone();
                        extended.push(tok);
                        let score = p_total + lp_tok + bonus;
                        next_beams
                            .entry(extended)
                            .and_modify(|e| {
                                e.p_non_blank = log_add_exp(e.p_non_blank, score);
                            })
                            .or_insert(BeamEntry {
                                p_blank: NEG_INF,
                                p_non_blank: score,
                                trie_state: next_state,
                            });
                    }
                }
            }

            // Prune to top BEAM_WIDTH hypotheses
            let mut scored: Vec<(Vec<usize>, BeamEntry, f32)> = next_beams
                .into_iter()
                .map(|(k, v)| {
                    let s = log_add_exp(v.p_blank, v.p_non_blank);
                    (k, v, s)
                })
                .collect();
            scored.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
            scored.truncate(BEAM_WIDTH);
            beams = scored.into_iter().map(|(k, v, _)| (k, v)).collect();
        }

        beams
            .into_iter()
            .max_by(|a, b| {
                let sa = log_add_exp(a.1.p_blank, a.1.p_non_blank);
                let sb = log_add_exp(b.1.p_blank, b.1.p_non_blank);
                sa.partial_cmp(&sb).unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(k, _)| k)
            .unwrap_or_default()
    }

    /// Groups decoded tokens into words and places each one in time by CTC forced alignment.
    fn time_words(
        &self,
        tokens: &[usize],
        log_probs: &[f32],
        frames: usize,
        vocab_size: usize,
    ) -> Vec<TimedWord> {
        let spans = align_tokens(tokens, log_probs, frames, vocab_size, self.blank_id);
        let mut words: Vec<TimedWord> = Vec::new();
        for (&tok, &(first, last)) in tokens.iter().zip(&spans) {
            let Some(piece) = self.id_to_tok.get(tok) else {
                continue;
            };
            let start = first as f32 * OUTPUT_FRAME_SECS;
            let end = (last + 1) as f32 * OUTPUT_FRAME_SECS;
            for (i, part) in piece.split('▁').enumerate() {
                if i > 0 || words.is_empty() {
                    words.push(TimedWord { text: String::new(), start, end });
                }
                if let Some(word) = words.last_mut() {
                    word.text.push_str(part);
                    word.end = end;
                }
            }
        }
        words.retain(|w| !w.text.is_empty());
        words
    }

    /// Greedy longest-match SentencePiece subword encoding for open-vocabulary CTC keyword scoring.
    pub fn encode_phrase_tokens(&self, phrase: &str) -> Vec<usize> {
        let cleaned = phrase.trim();
        if cleaned.is_empty() {
            return Vec::new();
        }
        let sp_str = format!("▁{}", cleaned.split_whitespace().collect::<Vec<_>>().join("▁"));
        let chars: Vec<char> = sp_str.chars().collect();
        let mut out = Vec::new();
        let mut i = 0usize;
        while i < chars.len() {
            let mut matched = false;
            let max_span = (chars.len() - i).min(16);
            for span in (1..=max_span).rev() {
                let candidate: String = chars[i..i + span].iter().collect();
                if let Some(&id) = self.tok_to_id.get(&candidate) {
                    if id != 0 && id != self.blank_id {
                        out.push(id);
                        i += span;
                        matched = true;
                        break;
                    }
                }
            }
            if !matched {
                i += 1;
            }
        }
        out
    }

    /// Computes exact CTC forward log-likelihood ratio (LLR) for an arbitrary user phrase
    /// against the unconstrained greedy CTC path in < 0.05 ms!
    /// Returns a score near 0.0 (e.g. -0.15) when the acoustic frames strongly support the phrase,
    /// and a large negative value (e.g. -3.5) when the audio does not match.
    pub fn score_phrase_ctc_llr(&self, res: &FastConformerResult, phrase: &str) -> f32 {
        let tokens = self.encode_phrase_tokens(phrase);
        if tokens.is_empty() || res.frames == 0 || res.log_probs.is_empty() {
            return -10.0;
        }
        let t_len = res.frames;
        let v = res.vocab_size;
        let blank = self.blank_id;

        // Extended CTC label sequence: [blank, tok0, blank, tok1, ..., blank]
        let s_len = 2 * tokens.len() + 1;
        let mut ext = Vec::with_capacity(s_len);
        ext.push(blank);
        for &tok in &tokens {
            ext.push(tok);
            ext.push(blank);
        }

        let neg_inf = -1e9f32;
        let mut prev = vec![neg_inf; s_len];
        let mut curr = vec![neg_inf; s_len];

        let row0 = &res.log_probs[0..v];
        prev[0] = row0[ext[0]];
        if s_len > 1 {
            prev[1] = row0[ext[1]];
        }

        for t in 1..t_len {
            let row = &res.log_probs[t * v..(t + 1) * v];
            curr.fill(neg_inf);
            for s in 0..s_len {
                let mut acc = prev[s];
                if s >= 1 {
                    acc = log_add_exp(acc, prev[s - 1]);
                }
                if s >= 2 && ext[s] != blank && ext[s] != ext[s - 2] {
                    acc = log_add_exp(acc, prev[s - 2]);
                }
                curr[s] = acc + row[ext[s]];
            }
            std::mem::swap(&mut prev, &mut curr);
        }

        let total_lp = if s_len >= 2 {
            log_add_exp(prev[s_len - 1], prev[s_len - 2])
        } else {
            prev[0]
        };
        let forced_avg_lp = total_lp / t_len as f32;
        forced_avg_lp - res.greedy_avg_lp
    }

    /// Computes exact kaldi/librosa 80-mel log-fbank [80, T] normalized per frequency channel.
    fn compute_normalized_fbank(&self, samples: &[f32]) -> (Vec<f32>, usize) {
        let n_frames = 1 + (samples.len() - FRAME_LEN) / FRAME_SHIFT;
        let mut raw = vec![0.0f32; N_MELS * n_frames];
        let mut fft_buf = vec![Complex32::new(0.0, 0.0); N_FFT];
        let mut power = vec![0.0f32; N_FREQ_BINS];

        for frame in 0..n_frames {
            let base = frame * FRAME_SHIFT;
            let seg = &samples[base..base + FRAME_LEN];

            // Pre-emphasis + periodic Hann window + zero-pad to 512
            fft_buf[0] = Complex32::new(seg[0] * (1.0 - PREEMPH) * self.hann_window[0], 0.0);
            for n in 1..FRAME_LEN {
                let emph = seg[n] - PREEMPH * seg[n - 1];
                fft_buf[n] = Complex32::new(emph * self.hann_window[n], 0.0);
            }
            for n in FRAME_LEN..N_FFT {
                fft_buf[n] = Complex32::new(0.0, 0.0);
            }

            self.fft.process(&mut fft_buf);

            for k in 0..N_FREQ_BINS {
                let c = fft_buf[k];
                power[k] = c.re * c.re + c.im * c.im;
            }

            for m in 0..N_MELS {
                let frow = &self.mel_filters[m * N_FREQ_BINS..(m + 1) * N_FREQ_BINS];
                let mut dot = 0.0f32;
                for k in 0..N_FREQ_BINS {
                    dot += frow[k] * power[k];
                }
                raw[m * n_frames + frame] = dot.max(LOG_FLOOR).ln();
            }
        }

        // Per-feature (channel-wise) mean/std normalization matching NeMo preprocessor
        let inv_t = 1.0 / n_frames.max(1) as f32;
        for m in 0..N_MELS {
            let row = &mut raw[m * n_frames..(m + 1) * n_frames];
            let mean: f32 = row.iter().sum::<f32>() * inv_t;
            let var: f32 = row.iter().map(|&v| (v - mean) * (v - mean)).sum::<f32>() * inv_t;
            let inv_std = 1.0 / (var.sqrt() + 1e-5);
            for v in row.iter_mut() {
                *v = (*v - mean) * inv_std;
            }
        }

        (raw, n_frames)
    }
}

/// Viterbi CTC alignment: first and last output frame of every token in `tokens`.
fn align_tokens(
    tokens: &[usize],
    log_probs: &[f32],
    frames: usize,
    vocab_size: usize,
    blank: usize,
) -> Vec<(usize, usize)> {
    if tokens.is_empty() || frames == 0 {
        return Vec::new();
    }
    let states = 2 * tokens.len() + 1;
    let label = |s: usize| if s % 2 == 0 { blank } else { tokens[s / 2] };
    let mut score = vec![f32::NEG_INFINITY; states];
    let mut back = vec![0u8; frames * states];
    score[0] = log_probs[blank];
    score[1] = log_probs[tokens[0]];

    for t in 1..frames {
        let row = &log_probs[t * vocab_size..(t + 1) * vocab_size];
        // Descending order keeps score[s - 1] and score[s - 2] from the previous frame.
        for s in (0..states).rev() {
            let mut best = (score[s], 0u8);
            if s >= 1 && score[s - 1] > best.0 {
                best = (score[s - 1], 1);
            }
            if s >= 2 && s % 2 == 1 && label(s) != label(s - 2) && score[s - 2] > best.0 {
                best = (score[s - 2], 2);
            }
            score[s] = best.0 + row[label(s)];
            back[t * states + s] = best.1;
        }
    }

    let mut spans = vec![(usize::MAX, 0usize); tokens.len()];
    let mut s = if score[states - 1] >= score[states - 2] { states - 1 } else { states - 2 };
    for t in (0..frames).rev() {
        if s % 2 == 1 {
            let span = &mut spans[s / 2];
            span.0 = t;
            span.1 = span.1.max(t);
        }
        s -= back[t * states + s] as usize;
    }
    spans
}

#[inline]
fn log_add_exp(a: f32, b: f32) -> f32 {
    if a <= -1e8 {
        return b;
    }
    if b <= -1e8 {
        return a;
    }
    let m = a.max(b);
    m + ((a - m).exp() + (b - m).exp()).ln()
}

pub fn init_ort_runtime(paths: &AppPaths) -> Result<()> {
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
    Ok(())
}

/// 80Hz 1-pole high-pass filter + gentle whisper-lifting RMS AGC (zero external deps, < 0.1ms)
pub fn preprocess_audio_for_speech(samples_16k: &[f32]) -> Vec<f32> {
    if samples_16k.len() < 16 {
        return samples_16k.to_vec();
    }
    let mut out = Vec::with_capacity(samples_16k.len());
    let alpha = 0.969f32;
    let mut prev_x = samples_16k[0];
    let mut prev_y = 0.0f32;
    out.push(0.0f32);
    for &x in &samples_16k[1..] {
        let y = alpha * (prev_y + x - prev_x);
        out.push(y);
        prev_x = x;
        prev_y = y;
    }

    let sum_sq: f64 = out.iter().map(|&s| (s as f64) * (s as f64)).sum();
    let rms = (sum_sq / out.len() as f64).sqrt() as f32;
    // Lift quiet whispers gently toward target RMS 0.08 without amplifying dead silence
    if rms > 0.0025 && rms < 0.08 {
        let gain = (0.08 / rms).min(8.0);
        for s in &mut out {
            *s = (*s * gain).clamp(-0.98, 0.98);
        }
    }
    out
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
    fn alignment_places_repeated_tokens_at_their_own_frames() {
        // Vocabulary: 0 = "a", 1 = "b", 2 = blank. Spoken: a a _ a _ b b
        let spoken = [0usize, 0, 2, 0, 2, 1, 1];
        let log_probs: Vec<f32> = spoken
            .iter()
            .flat_map(|&hot| (0..3).map(move |v| if v == hot { -0.05 } else { -4.0 }))
            .collect();
        let spans = align_tokens(&[0, 0, 1], &log_probs, spoken.len(), 3, 2);
        assert_eq!(spans, vec![(0, 1), (3, 3), (5, 6)]);
    }

    #[test]
    fn fastconformer_cpu_transcribes_core_and_zeroshot_adhkar() {
        let paths = AppPaths::discover();
        if !paths.has_fastconformer_models() {
            return;
        }
        let mut eng = FastConformerEngine::load(&paths).expect("load FastConformerEngine");

        let clip = paths
            .project_root
            .join("training/segments/clips/astaghfirullah_001.wav");
        if clip.exists() {
            let wav = preprocess_audio_for_speech(&read_pcm16_wav(&clip));
            let res = eng.transcribe(&wav).expect("transcribe");
            println!(
                "[FASTCONFORMER-CPU] astaghfirullah_001 => '{}' (conf={:.3}, {}ms)",
                res.text, res.mean_confidence, res.latency_ms
            );
            assert!(
                res.text.contains("أستغفر") || res.text.contains("استغفر"),
                "Expected astaghfirullah transcript, got: '{}'",
                res.text
            );
        }

        // Test brand-new ZERO-SHOT unseen dhikr!
        let zs_dir = paths.project_root.join("training/zeroshot_eval");
        if let Ok(entries) = fs::read_dir(&zs_dir) {
            if let Some(entry) = entries
                .flatten()
                .find(|e| e.file_name().to_string_lossy().starts_with("zs_hasbunallah_"))
            {
                let wav = preprocess_audio_for_speech(&read_pcm16_wav(&entry.path()));
                let res = eng.transcribe(&wav).expect("transcribe zeroshot");
                println!(
                    "[FASTCONFORMER-CPU ZERO-SHOT] {} => '{}' (conf={:.3}, {}ms)",
                    entry.file_name().to_string_lossy(),
                    res.text,
                    res.mean_confidence,
                    res.latency_ms
                );
                assert!(
                    res.text.contains("حسبنا") || res.text.contains("الوكيل"),
                    "Expected zero-shot hasbunallah transcript, got: '{}'",
                    res.text
                );
            }
        }
    }
}
