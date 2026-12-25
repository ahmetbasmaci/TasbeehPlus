//! Repeat-count benchmark of the live listener: is the number right, and how late does it appear?
//!
//! Simulates a microphone in 10 ms callbacks with the real decode cost, so a decoder that is too slow
//! shows up as delay. Usage: count_bench [--suite glued,mixed] [--save NAME] [--denoise off]
//! [--vad 0.25] [--voice CLIP.wav] [--wird KEY,KEY] [-v|-vv]. `--voice` turns speaker verification on, enrolled from that recording.
//! `--wird` tracks only those adhkar; everything else said should then count nothing.
mod support;

use std::time::Instant;

use support::{arg, load_clips, score, Counted, CALLBACKS_PER_SEC};
use tasbeehplus_desktop_lib::ai::engine::{l2_normalize_in_place, AiEngine};
use tasbeehplus_desktop_lib::audio::listener::{ListenContext, TasbeehListener};
use tasbeehplus_desktop_lib::audio::resample::StreamResampler;
use tasbeehplus_desktop_lib::config::AppPaths;
use tasbeehplus_desktop_lib::domain::{AppSettings, UserVoiceProfile};
use tasbeehplus_desktop_lib::storage::db::Database;

fn main() {
    let paths = AppPaths::discover();
    let db = std::env::temp_dir().join("tasbeeh_count_bench.db");
    let mut dhikrs = Database::open(&db).unwrap().get_all_dhikrs().unwrap();
    if let Some(keys) = arg("--wird") {
        dhikrs.retain(|d| keys.split(',').any(|k| k == d.key));
    }
    let mut settings = AppSettings::default();
    // Whisper runs on its own thread in the app and is not part of live counting.
    settings.engine_mode = "fastconformer".into();
    settings.denoiser_enabled = arg("--denoise").as_deref() != Some("off");
    if let Some(threshold) = arg("--vad") {
        settings.vad_threshold = threshold.parse().unwrap();
    }
    let mut engine = AiEngine::load(&paths, &settings).unwrap();
    let clips = load_clips(&paths.project_root, arg("--suite").as_deref());
    let voice = arg("--voice").map(|file| enroll(&mut engine, &paths, &file));
    let verbose = std::env::args().any(|a| a == "-vv");

    score("live listener", &paths.project_root, &clips, |clip| {
        let mut listener = TasbeehListener::new(&paths, &settings).unwrap();
        let mut ctx = ListenContext {
            engine: &mut engine,
            settings: &settings,
            dhikrs: &dhikrs,
            voice_profile: voice.as_ref(),
        };
        let mut resampler = StreamResampler::new(clip.rate, 1);
        let (rate, callback) = (clip.rate as f64, (clip.rate / CALLBACKS_PER_SEC) as usize);
        let (mut now, mut fed, mut compute) = (0.0f64, 0usize, 0.0f64);
        let (mut counts, mut results) = (Vec::new(), Vec::new());
        while fed < clip.samples.len() {
            // Everything the microphone delivered by `now`, at least one callback.
            let due = ((now * rate) as usize / callback * callback).max(fed + callback).min(clip.samples.len());
            now = now.max(due as f64 / rate);
            let started = Instant::now();
            listener.push(&resampler.process(&clip.samples[fed..due]), &mut ctx, &mut results);
            listener.poll(&mut ctx, &mut results);
            if due == clip.samples.len() {
                listener.flush(&mut ctx, &mut results);
            }
            let cost = started.elapsed().as_secs_f64();
            fed = due;
            now += cost;
            compute += cost;
            for result in results.drain(..) {
                if verbose {
                    let total: i64 = result.hits.iter().map(|h| h.count).sum();
                    println!("  {} @{now:.2} +{total} {} conf={:.2} {}ms final={} {}", clip.file, result.decision, result.confidence, result.latency_ms, result.is_final, result.transcript);
                }
                counts.extend(result.hits.iter().map(|h| Counted {
                    key: dhikrs.iter().find(|d| d.id == h.dhikr_id).unwrap().key.clone(),
                    count: h.count,
                    at: now,
                }));
            }
        }
        (counts, compute)
    });
}

/// Averages 2.5 s windows over the first 12 s, like enrollment in the app.
fn enroll(engine: &mut AiEngine, paths: &AppPaths, file: &str) -> UserVoiceProfile {
    let (samples, rate) = support::read_wav(&paths.project_root.join("training/count_eval").join(file));
    let audio = StreamResampler::new(rate, 1).process(&samples);
    let audio = engine.enhance_audio(&audio[..audio.len().min(12 * 16_000)], true);
    let mut average: Vec<f32> = Vec::new();
    for window in audio.windows(40_000).step_by(20_000) {
        let embedding = engine.extract_speaker_embedding(window).unwrap();
        average.resize(embedding.len(), 0.0);
        average.iter_mut().zip(&embedding).for_each(|(a, e)| *a += e);
    }
    l2_normalize_in_place(&mut average);
    UserVoiceProfile {
        display_name: "bench".into(),
        prototypes: vec![average.clone()],
        embedding: average,
        sample_count: 1,
        updated_at_utc: String::new(),
    }
}
