//! Live dhikr counting over a continuous 16 kHz stream.
//!
//! While the user is speaking, a short sliding window is decoded several times per second. Every
//! recognized repetition has a position in absolute stream time, so a repetition is counted exactly
//! once no matter how many overlapping windows contain it, and the window can be trimmed right after
//! the last counted repetition. Counting therefore never saturates during long uninterrupted tasbeeh.

use std::time::Instant;

use anyhow::Result;

use crate::ai::engine::{build_vad, compute_rms, AiEngine};
use crate::ai::fastconformer::{FastConformerResult, TimedWord};
use crate::ai::sherpa_ffi::SileroVad;
use crate::config::AppPaths;
use crate::domain::matcher::{
    group_hits, is_pure_casual_filler_transcript, match_dhikr_spans, normalize_arabic, untracked_adhkar,
    DhikrSpan,
};
use crate::domain::{AppSettings, DhikrHit, DhikrItem, UserVoiceProfile};

pub const SAMPLE_RATE: usize = 16_000;

/// The VAD confirms speech only after ~0.2 s; this much earlier audio is kept so the first syllable survives.
const PREROLL: usize = ms(400);
const FIRST_DECODE_AFTER: usize = ms(700);
const MIN_DECODE_STEP: usize = ms(240);
/// Never spend more than 1/4 of real time decoding, however slow the CPU is.
const DECODE_STEP_PER_COST: f32 = 4.0;
/// A repetition is counted once this much audio follows it, so its last word cannot still change.
const SETTLE_SECS: f64 = 0.20;
/// Trim the window behind the last counted repetition once it grows past this.
const TRIM_AFTER: usize = ms(3_000);
/// Word times mark where the model is certain, up to ~0.4 s after the word actually begins.
const TRIM_MARGIN: usize = ms(450);
/// How far the start of one repetition may move between decodes, as a share of the distance to its
/// neighbours: generous for calm tasbeeh, strict when repetitions are packed ~0.4 s apart.
const JITTER_SHARE: f64 = 0.45;
const JITTER_MIN_SECS: f64 = 0.20;
const JITTER_MAX_SECS: f64 = 0.40;
/// Hard cap when nothing was counted (ordinary conversation, or one very long dhikr).
const MAX_WINDOW: usize = ms(10_000);
const KEEP_AFTER_CAP: usize = ms(7_000);
const MIN_UTTERANCE: usize = ms(250);

const SPEAKER_WINDOW: usize = ms(2_800);
const SPEAKER_RECHECK: u64 = ms(2_000) as u64;
const SPEAKER_STICKY: u64 = ms(12_000) as u64;

/// Denoising costs ~5x the recognizer itself and blurs fast syllables: with fan noise at 10, 3 and 0 dB
/// the raw audio counted better every time (count_bench). It is left for speech drowned in noise.
const DENOISE_BELOW_SNR_DB: f32 = 2.0;

const MIN_ASR_DIRECT_CONFIDENCE: f32 = 0.45;
/// Below this, the first repetition of an utterance must appear in two decodes in a row: the opening of
/// "الله يعطيك العافية" reads as "الله أكبر" for a moment.
const SURE_AT_ONCE_CONFIDENCE: f32 = 0.85;
/// A dhikr surrounded by mostly other words needs a clearer reading than tasbeeh does.
const MIN_CONFIDENCE_AMID_SPEECH: f32 = 0.70;
const MIN_ASR_RESCUE_CONFIDENCE: f32 = 0.26;
const CTC_RESCUE_MIN_LLR: f32 = -0.36;
const CTC_RESCUE_MIN_MARGIN: f32 = 0.22;
const CTC_RESCUE_MAX_SAMPLES: usize = ms(6_000);

const fn ms(v: usize) -> usize {
    v * SAMPLE_RATE / 1000
}

/// Everything recognition needs that can change while listening.
pub struct ListenContext<'a> {
    pub engine: &'a mut AiEngine,
    pub settings: &'a AppSettings,
    pub dhikrs: &'a [DhikrItem],
    pub voice_profile: Option<&'a UserVoiceProfile>,
}

/// One decode worth reporting: new counts, or an utterance that ended without any.
pub struct Recognition {
    /// Newly counted repetitions only.
    pub hits: Vec<DhikrHit>,
    pub transcript: String,
    pub confidence: f32,
    pub decision: &'static str,
    pub latency_ms: u64,
    pub is_final: bool,
    pub speaker_similarity: f32,
    pub speaker_accepted: bool,
    /// Raw audio behind this decision (user feedback clips, Whisper verification).
    pub samples: Vec<f32>,
    /// Counts already credited to the whole utterance, this decode included.
    pub utterance_hits: Vec<DhikrHit>,
    /// `samples` holds the complete utterance (nothing was trimmed).
    pub covers_utterance: bool,
}

pub struct TasbeehListener {
    vad: SileroVad,
    pending: Vec<f32>,
    /// Audio being decoded; before speech starts it holds the pre-roll.
    window: Vec<f32>,
    /// Absolute position of the sample following `window`.
    position: u64,
    speaking: bool,
    utterance_start: u64,
    next_decode_at: u64,
    /// Counted repetitions still inside the window, as absolute (start, end) seconds. Positions
    /// follow the latest decode, because the model refines them as more audio arrives.
    counted: Vec<(f64, f64)>,
    /// Where the previous decode of this utterance saw repetitions, counted or not.
    last_seen: Vec<(f64, f64)>,
    /// Start of the last repetition counted before the window was trimmed. Anything starting there or
    /// earlier is only acoustic context, and its cut-off words must never count again.
    settled_until: f64,
    utterance_spans: Vec<DhikrSpan>,
    noise_rms: Option<f32>,
    speaker: SpeakerGate,
}

impl TasbeehListener {
    pub fn new(paths: &AppPaths, settings: &AppSettings) -> Result<Self> {
        Ok(Self {
            vad: build_vad(paths, settings)?,
            pending: Vec::new(),
            window: Vec::new(),
            position: 0,
            speaking: false,
            utterance_start: 0,
            next_decode_at: 0,
            counted: Vec::new(),
            last_seen: Vec::new(),
            settled_until: f64::NEG_INFINITY,
            utterance_spans: Vec::new(),
            noise_rms: None,
            speaker: SpeakerGate::default(),
        })
    }

    /// Feeds audio. Utterances that end inside `chunk` are finalized immediately.
    pub fn push(&mut self, chunk: &[f32], ctx: &mut ListenContext<'_>, out: &mut Vec<Recognition>) {
        self.pending.extend_from_slice(chunk);
        let frame_len = self.vad.window_size();
        let usable = self.pending.len() / frame_len * frame_len;
        let frames: Vec<f32> = self.pending.drain(..usable).collect();
        for frame in frames.chunks_exact(frame_len) {
            self.push_frame(frame, ctx, out);
        }
    }

    fn push_frame(
        &mut self,
        frame: &[f32],
        ctx: &mut ListenContext<'_>,
        out: &mut Vec<Recognition>,
    ) {
        self.vad.accept_waveform(frame);
        self.window.extend_from_slice(frame);
        self.position += frame.len() as u64;
        while !self.vad.is_empty() {
            self.vad.pop();
        }

        match (self.speaking, self.vad.is_speech()) {
            (false, true) => {
                self.speaking = true;
                self.utterance_start = self.window_start();
                self.next_decode_at = self.utterance_start + FIRST_DECODE_AFTER as u64;
            }
            (true, false) => self.finish_utterance(ctx, out),
            (false, false) => {
                self.track_noise(frame);
                let excess = self.window.len().saturating_sub(PREROLL);
                self.window.drain(..excess);
            }
            (true, true) => {
                if !ctx.engine.supports_live_counting() && self.window.len() >= MAX_WINDOW {
                    self.finish_utterance(ctx, out);
                    self.speaking = true;
                }
            }
        }
    }

    /// Decodes the current window if speech is in progress and a decode is due.
    /// Call after all available audio was pushed, so a slow CPU skips decodes instead of lagging.
    pub fn poll(&mut self, ctx: &mut ListenContext<'_>, out: &mut Vec<Recognition>) {
        if !self.speaking
            || self.position < self.next_decode_at
            || !ctx.engine.supports_live_counting()
        {
            return;
        }
        let started = Instant::now();
        out.extend(self.decode(ctx, false));
        self.trim_window();
        let cost = started.elapsed().as_secs_f32() * SAMPLE_RATE as f32;
        let step = ((cost * DECODE_STEP_PER_COST) as usize).max(MIN_DECODE_STEP);
        self.next_decode_at = self.position + step as u64;
    }

    /// Finalizes speech in progress (pause, stop, microphone change).
    pub fn flush(&mut self, ctx: &mut ListenContext<'_>, out: &mut Vec<Recognition>) {
        if self.speaking {
            self.finish_utterance(ctx, out);
        }
    }

    fn finish_utterance(&mut self, ctx: &mut ListenContext<'_>, out: &mut Vec<Recognition>) {
        if self.window.len() >= MIN_UTTERANCE {
            out.extend(self.decode(ctx, true));
        }
        self.speaking = false;
        // Dropping decoded audio keeps the next pre-roll from repeating the end of this utterance.
        self.window.clear();
        self.counted.clear();
        self.last_seen.clear();
        self.utterance_spans.clear();
        self.utterance_start = self.position;
    }

    fn window_start(&self) -> u64 {
        self.position - self.window.len() as u64
    }

    fn decode(&mut self, ctx: &mut ListenContext<'_>, is_final: bool) -> Option<Recognition> {
        let started = Instant::now();
        let denoise = ctx.settings.denoiser_enabled && self.is_noisy();
        let clean = ctx.engine.enhance_audio(&self.window, denoise);
        let hotwords: Vec<String> = ctx
            .dhikrs
            .iter()
            .filter(|d| d.is_enabled)
            .flat_map(|d| std::iter::once(&d.canonical_phrase).chain(&d.aliases).cloned())
            .collect();
        let mut asr = ctx.engine.transcribe_universal(&clean, &hotwords);
        if asr.words.is_empty() && !asr.text.is_empty() {
            asr.words = evenly_timed_words(&asr.text, self.window.len());
        }

        let origin = self.window_start() as f64 / SAMPLE_RATE as f64;
        drop_settled_words(&mut asr.words, self.settled_until - origin);
        let (spans, mut decision) = interpret(&asr, ctx);
        let window_end = self.position as f64 / SAMPLE_RATE as f64;
        let positions: Vec<(f64, f64)> = spans
            .iter()
            .map(|s| (origin + s.start as f64, origin + s.end as f64))
            .collect();
        let is_new = self.track_counted(&positions);
        let trusted = !self.utterance_spans.is_empty() || asr.mean_confidence >= SURE_AT_ONCE_CONFIDENCE;
        let last_seen = std::mem::replace(&mut self.last_seen, positions.clone());
        let mut fresh: Vec<DhikrSpan> = spans
            .into_iter()
            .zip(is_new.into_iter().zip(positions))
            .filter(|(s, (is_new, position))| {
                let settled = origin + s.end as f64 + SETTLE_SECS <= window_end;
                let confirmed = trusted || seen_before(&last_seen, *position);
                *is_new && (is_final || (settled && confirmed && !s.may_extend))
            })
            .map(|(s, _)| s)
            .collect();

        if is_final
            && fresh.is_empty()
            && self.utterance_spans.is_empty()
            && matches!(decision, "ignored-speech" | "low-conf-reject")
            && asr.mean_confidence >= MIN_ASR_RESCUE_CONFIDENCE
            && self.window.len() <= CTC_RESCUE_MAX_SAMPLES
        {
            if let Some(span) = rescue_via_ctc_llr(ctx.engine, &asr, ctx.dhikrs) {
                decision = "ctc-open-vocab";
                fresh.push(span);
            }
        }

        // Nothing new: stay silent unless a whole utterance ended without a single count.
        if fresh.is_empty() && !(is_final && self.utterance_spans.is_empty()) {
            return None;
        }

        let (speaker_similarity, speaker_accepted) =
            self.speaker.check(ctx, &clean, self.position);
        if !speaker_accepted {
            // Leave the repetitions uncounted; a later window may still confirm the speaker.
            return is_final.then(|| {
                self.report(&asr, Vec::new(), "speaker-rejected", started, true, speaker_similarity, false)
            });
        }

        for span in &fresh {
            self.counted.push((origin + span.start as f64, origin + span.end as f64));
        }
        self.utterance_spans.extend(fresh.iter().cloned());
        let hits = group_hits(fresh.iter());
        Some(self.report(&asr, hits, decision, started, is_final, speaker_similarity, true))
    }

    #[allow(clippy::too_many_arguments)]
    fn report(
        &self,
        asr: &FastConformerResult,
        hits: Vec<DhikrHit>,
        decision: &'static str,
        started: Instant,
        is_final: bool,
        speaker_similarity: f32,
        speaker_accepted: bool,
    ) -> Recognition {
        Recognition {
            hits,
            // Never surface what somebody else said.
            transcript: if speaker_accepted { asr.text.clone() } else { String::new() },
            confidence: asr.mean_confidence,
            decision,
            latency_ms: started.elapsed().as_millis() as u64,
            is_final,
            speaker_similarity,
            speaker_accepted,
            samples: self.window.clone(),
            utterance_hits: group_hits(self.utterance_spans.iter()),
            covers_utterance: self.window_start() == self.utterance_start,
        }
    }

    /// Tells which recognized positions are new, and refreshes the ones already counted.
    fn track_counted(&mut self, positions: &[(f64, f64)]) -> Vec<bool> {
        let mut refreshed = vec![None; self.counted.len()];
        let is_new = positions
            .iter()
            .enumerate()
            .map(|(i, &span)| {
                let jitter = allowed_jitter(positions, i);
                let settled = span.0 <= self.settled_until + jitter;
                match self.nearest_counted(span, jitter) {
                    // One counted repetition cannot account for two separate ones in the same decode.
                    Some(k) if refreshed[k].is_some() => {
                        !settled && (span.0 - self.counted[k].0).abs() >= JITTER_MIN_SECS
                    }
                    Some(k) => {
                        refreshed[k] = Some(span);
                        false
                    }
                    None => !settled,
                }
            })
            .collect();
        for (old, new) in self.counted.iter_mut().zip(refreshed) {
            *old = new.unwrap_or(*old);
        }
        is_new
    }

    fn nearest_counted(&self, span: (f64, f64), jitter: f64) -> Option<usize> {
        (0..self.counted.len())
            .filter(|&k| same_repetition(self.counted[k], span, jitter))
            .min_by(|&a, &b| {
                let distance = |k: usize| (self.counted[k].0 - span.0).abs();
                distance(a).total_cmp(&distance(b))
            })
    }

    fn trim_window(&mut self) {
        let start = self.window_start();
        let mut cut = 0usize;
        if self.window.len() > TRIM_AFTER {
            if let Some(&last) = self.counted.iter().max_by(|a, b| a.0.total_cmp(&b.0)) {
                let keep_from = (last.0 * SAMPLE_RATE as f64) as u64;
                cut = (keep_from.saturating_sub(start) as usize).saturating_sub(TRIM_MARGIN);
                if cut > 0 {
                    self.settled_until = last.0;
                }
            }
        }
        if self.window.len() - cut > MAX_WINDOW {
            cut = self.window.len() - KEEP_AFTER_CAP;
        }
        if cut > 0 {
            self.window.drain(..cut);
            let kept_from = self.window_start() as f64 / SAMPLE_RATE as f64;
            self.counted.retain(|c| c.1 > kept_from);
        }
    }

    fn track_noise(&mut self, frame: &[f32]) {
        let rms = compute_rms(frame);
        // Follow drops quickly and rises slowly, so speech the VAD missed is not taken for noise.
        self.noise_rms = Some(match self.noise_rms {
            None => rms,
            Some(n) if rms < n => n + (rms - n) * 0.2,
            Some(n) => n + (rms - n) * 0.02,
        });
    }

    fn is_noisy(&self) -> bool {
        let Some(noise) = self.noise_rms else {
            return false;
        };
        let speech = compute_rms(&self.window);
        speech < noise * 10f32.powf(DENOISE_BELOW_SNR_DB / 20.0)
    }
}

/// Speaker verification with a short memory, so it does not run on every decode.
#[derive(Default)]
struct SpeakerGate {
    recent_speech: Vec<f32>,
    similarity: f32,
    fresh_until: u64,
    sticky_until: u64,
}

impl SpeakerGate {
    fn check(&mut self, ctx: &mut ListenContext<'_>, clean: &[f32], position: u64) -> (f32, bool) {
        if !ctx.settings.speaker_verification_enabled {
            return (1.0, true);
        }
        let dim = ctx.engine.speaker_embedding_dim();
        let prototypes: Vec<Vec<f32>> = ctx
            .voice_profile
            .map(UserVoiceProfile::all_prototypes)
            .unwrap_or_default()
            .into_iter()
            .filter(|p| p.len() == dim)
            .collect();
        if prototypes.is_empty() {
            return (1.0, true);
        }
        if position < self.fresh_until {
            return (self.similarity, true);
        }

        // Short utterances borrow earlier speech: embeddings are unreliable below ~2 s.
        let audio = if clean.len() >= ms(1_800) {
            &clean[clean.len().saturating_sub(SPEAKER_WINDOW)..]
        } else {
            self.recent_speech.extend_from_slice(clean);
            let excess = self.recent_speech.len().saturating_sub(SPEAKER_WINDOW);
            self.recent_speech.drain(..excess);
            &self.recent_speech[..]
        };
        let Some(embedding) = ctx.engine.extract_speaker_embedding(audio) else {
            return (1.0, true);
        };
        let (similarity, z_score) = ctx.engine.verify_speaker_prototypes(&embedding, &prototypes);
        self.similarity = similarity;

        let threshold = ctx.settings.speaker_threshold.clamp(0.30, 0.85);
        let strong = similarity >= threshold
            || (z_score >= 2.25 && similarity >= (threshold - 0.06).max(0.34));
        let sticky =
            position < self.sticky_until && similarity >= (threshold - 0.10).max(0.34);
        if strong {
            self.sticky_until = position + SPEAKER_STICKY;
        } else if similarity < 0.28 {
            self.sticky_until = 0;
        }
        if strong || sticky {
            self.fresh_until = position + SPEAKER_RECHECK;
        }
        (similarity, strong || sticky)
    }
}

/// Trimming leaves the tail of an already counted repetition at the front of the window. Joined to the
/// next words it can pass for one more ("إلا الله | لا إله"), so it must not reach the matcher.
fn drop_settled_words(words: &mut Vec<TimedWord>, settled_until: f64) {
    const HALF_FRAME_SECS: f64 = 0.04;
    words.retain(|w| w.start as f64 >= settled_until - HALF_FRAME_SECS);
}

fn allowed_jitter(positions: &[(f64, f64)], i: usize) -> f64 {
    let before = i.checked_sub(1).map(|p| positions[i].0 - positions[p].0);
    let after = positions.get(i + 1).map(|n| n.0 - positions[i].0);
    let gap = before.into_iter().chain(after).fold(f64::INFINITY, f64::min);
    (gap * JITTER_SHARE).clamp(JITTER_MIN_SECS, JITTER_MAX_SECS)
}

/// Compares starts: a word's end keeps stretching until the next word is heard. A phrase first counted
/// from a later word ("صل على محمد", then "اللهم صل على محمد") starts well inside the longer span.
fn same_repetition(a: (f64, f64), b: (f64, f64), jitter: f64) -> bool {
    let opens_inside = |outer: (f64, f64), inner: (f64, f64)| {
        outer.0 <= inner.0 && inner.0 <= outer.0 + (outer.1 - outer.0) * 0.6
    };
    (a.0 - b.0).abs() < jitter || opens_inside(a, b) || opens_inside(b, a)
}

fn interpret(asr: &FastConformerResult, ctx: &ListenContext<'_>) -> (Vec<DhikrSpan>, &'static str) {
    if asr.words.is_empty() || asr.mean_confidence < MIN_ASR_DIRECT_CONFIDENCE {
        return (Vec::new(), "low-conf-reject");
    }
    if is_pure_casual_filler_transcript(&asr.text, ctx.dhikrs) {
        return (Vec::new(), "filler-veto");
    }
    let spans = match_dhikr_spans(&asr.words, ctx.dhikrs, ctx.settings.fuzzy_match_threshold);
    if asr.mean_confidence < MIN_CONFIDENCE_AMID_SPEECH && mostly_other_words(&asr.words, &spans) {
        return (Vec::new(), "ignored-speech");
    }
    let decision = if spans.is_empty() { "ignored-speech" } else { "fastconformer" };
    (spans, decision)
}

fn seen_before(last_seen: &[(f64, f64)], position: (f64, f64)) -> bool {
    last_seen.iter().any(|&seen| same_repetition(seen, position, JITTER_MAX_SECS))
}

fn mostly_other_words(words: &[TimedWord], spans: &[DhikrSpan]) -> bool {
    let inside = |w: &&TimedWord| spans.iter().any(|s| w.start >= s.start - 0.01 && w.end <= s.end + 0.01);
    words.iter().filter(inside).count() * 2 < words.len()
}

fn evenly_timed_words(text: &str, samples: usize) -> Vec<TimedWord> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let step = samples as f32 / SAMPLE_RATE as f32 / words.len().max(1) as f32;
    words
        .iter()
        .enumerate()
        .map(|(i, w)| TimedWord {
            text: w.to_string(),
            start: i as f32 * step,
            end: (i + 1) as f32 * step,
        })
        .collect()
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
) -> Option<DhikrSpan> {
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
    let untracked = untracked_adhkar(active_dhikrs);
    let competitors = FILLER_COMPETITORS.iter().copied().chain(untracked.iter().map(String::as_str));
    for filler in competitors {
        let f_llr = eng.score_phrase_ctc_llr(fc_res, filler);
        if f_llr + 0.15 >= best_llr {
            return None;
        }
    }

    Some(DhikrSpan {
        dhikr_id: best_dhikr.id,
        display_name: best_dhikr.display_name.clone(),
        start: fc_res.words.first().map_or(0.0, |w| w.start),
        end: fc_res.words.last().map_or(0.0, |w| w.end),
        confidence: (1.0 + best_llr).clamp(0.60, 0.99),
        matched_text: fc_res.text.clone(),
        may_extend: false,
    })
}

#[cfg(test)]
mod tests {
    use super::{mostly_other_words, seen_before, DhikrSpan, allowed_jitter, drop_settled_words, evenly_timed_words, same_repetition};

    #[test]
    fn tail_of_a_counted_repetition_is_not_matched_again() {
        // One word per second: the counted repetition starts at 2 s, its predecessor's tail before it.
        let mut words = evenly_timed_words("إلا الله لا إله إلا الله", 6 * super::SAMPLE_RATE);
        drop_settled_words(&mut words, f64::NEG_INFINITY);
        assert_eq!(words.len(), 6);
        drop_settled_words(&mut words, 2.0);
        assert_eq!(words[0].text, "لا");
        assert_eq!(words.len(), 4);
    }

    #[test]
    fn a_reading_that_vanishes_is_not_confirmed() {
        assert!(!seen_before(&[], (1.0, 1.5)));
        assert!(!seen_before(&[(3.0, 3.5)], (1.0, 1.5)));
        assert!(seen_before(&[(1.1, 1.4)], (1.0, 1.5)));
    }

    #[test]
    fn dhikr_amid_other_speech_is_recognized_as_such() {
        let words = evenly_timed_words("بعد وين كنت الله أكبر", 5 * super::SAMPLE_RATE);
        let span = DhikrSpan {
            dhikr_id: 1,
            display_name: String::new(),
            start: 3.0,
            end: 5.0,
            confidence: 1.0,
            matched_text: String::new(),
            may_extend: false,
        };
        assert!(mostly_other_words(&words, std::slice::from_ref(&span)));
        assert!(!mostly_other_words(&words[2..], &[span]));
    }

    #[test]
    fn repetitions_are_told_apart_by_position() {
        // Calm pace: a start that moved 0.27 s after trimming is still the same repetition.
        let calm = [(1.85, 2.4), (2.75, 3.15), (3.6, 4.0)];
        assert!(same_repetition((2.75, 3.15), (3.02, 3.50), allowed_jitter(&calm, 1)));
        // Very fast pace: the next repetition, 0.42 s later, is a different one.
        let fast = [(3.04, 3.20), (3.46, 3.62), (3.88, 4.04)];
        assert!(!same_repetition(fast[0], fast[1], allowed_jitter(&fast, 1)));
        // Same repetition once the longer phrase is complete.
        assert!(same_repetition((1.0, 1.6), (1.0, 3.0), 0.2));
        assert!(same_repetition((1.4, 2.0), (1.0, 2.0), 0.2));
    }
}
