//! Shared scoring for the repeat-count benchmarks (dataset: `training/build_count_eval.py`).
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

/// Microphone callbacks per simulated second (10 ms each).
pub const CALLBACKS_PER_SEC: u32 = 100;

pub struct Truth {
    pub key: String,
    /// End time of the repetition; `None` when only the total is known (real recordings).
    pub end: Option<f64>,
}
pub struct Clip {
    pub file: String,
    pub suite: String,
    pub events: Vec<Truth>,
    pub samples: Vec<f32>,
    pub rate: u32,
}
/// One count as the user would see it: which dhikr, how many, and at what wall-clock second.
pub struct Counted {
    pub key: String,
    pub count: i64,
    pub at: f64,
}

#[derive(Default)]
struct Score {
    clips: usize,
    exact: usize,
    truth: i64,
    missed: i64,
    extra: i64,
    seconds: f64,
    compute: f64,
    delays: Vec<f64>,
}

pub fn read_wav(path: &Path) -> (Vec<f32>, u32) {
    let bytes = std::fs::read(path).expect("read wav");
    let rate = u32::from_le_bytes(bytes[24..28].try_into().unwrap());
    let mut pos = 12;
    while pos + 8 <= bytes.len() {
        let size = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
        if &bytes[pos..pos + 4] == b"data" {
            let samples = bytes[pos + 8..(pos + 8 + size).min(bytes.len())]
                .chunks_exact(2)
                .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)
                .collect();
            return (samples, rate);
        }
        pos += 8 + size + size % 2;
    }
    (Vec::new(), rate)
}

pub fn load_clips(root: &Path, filter: Option<&str>) -> Vec<Clip> {
    let dir: PathBuf = root.join("training").join("count_eval");
    let text = std::fs::read_to_string(dir.join("manifest.jsonl"))
        .expect("run training/build_count_eval.py first");
    text.lines()
        .map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap())
        .filter(|v| filter.is_none_or(|f| f.split(',').any(|s| v["suite"].as_str().unwrap().starts_with(s))))
        .map(|v| (read_wav(&dir.join(v["file"].as_str().unwrap())), v))
        .map(|((samples, rate), v)| Clip {
            file: v["file"].as_str().unwrap().into(),
            suite: v["suite"].as_str().unwrap().into(),
            events: v["events"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| Truth { key: e["key"].as_str().unwrap().into(), end: e["end"].as_f64() })
                .collect(),
            samples,
            rate,
        })
        .collect()
}

/// `run` returns the counts plus the compute seconds spent on the clip.
pub fn score(tag: &str, root: &Path, clips: &[Clip], mut run: impl FnMut(&Clip) -> (Vec<Counted>, f64)) {
    let verbose = std::env::args().any(|a| a == "-v");
    let mut suites: BTreeMap<String, Score> = BTreeMap::new();
    for clip in clips {
        let (counted, compute) = run(clip);
        let s = suites.entry(clip.suite.clone()).or_default();
        let mut truth: HashMap<&str, Vec<Option<f64>>> = HashMap::new();
        for e in &clip.events {
            truth.entry(&e.key).or_default().push(e.end);
        }
        let mut got: HashMap<&str, Vec<f64>> = HashMap::new();
        for c in &counted {
            got.entry(&c.key).or_default().extend(std::iter::repeat_n(c.at, c.count as usize));
        }
        let (mut missed, mut extra) = (0, 0);
        for (key, ends) in &truth {
            let seen = got.get(key).map_or(0, Vec::len);
            missed += ends.len().saturating_sub(seen) as i64;
            extra += seen.saturating_sub(ends.len()) as i64;
            if seen == ends.len() {
                s.delays.extend(ends.iter().zip(&got[key]).filter_map(|(end, at)| end.map(|e| at - e)));
            }
        }
        extra += got.iter().filter(|(k, _)| !truth.contains_key(*k)).map(|(_, v)| v.len() as i64).sum::<i64>();
        s.clips += 1;
        s.exact += usize::from(missed == 0 && extra == 0);
        s.truth += clip.events.len() as i64;
        s.missed += missed;
        s.extra += extra;
        s.seconds += clip.samples.len() as f64 / clip.rate as f64;
        s.compute += compute;
        if verbose && (missed > 0 || extra > 0) {
            println!("  {} missed={missed} extra={extra}", clip.file);
        }
    }

    println!("\n[{tag}]\n{:<16}{:>9}{:>9}{:>8}{:>8}{:>11}{:>9}{:>7}", "suite", "exact", "truth", "missed", "extra", "delay p50", "p90", "load");
    let mut report = serde_json::Map::new();
    for (name, s) in &mut suites {
        s.delays.sort_by(f64::total_cmp);
        let pct = |p: f64| s.delays.get(((s.delays.len() as f64 - 1.0) * p).max(0.0) as usize).copied().unwrap_or(f64::NAN);
        let (p50, p90, load) = (pct(0.5), pct(0.9), s.compute / s.seconds);
        println!("{name:<16}{:>9}{:>9}{:>8}{:>8}{p50:>10.2}s{p90:>8.2}s{:>6.0}%", format!("{}/{}", s.exact, s.clips), s.truth, s.missed, s.extra, load * 100.0);
        report.insert(name.clone(), serde_json::json!({
            "clips": s.clips, "exact_clips": s.exact, "true_count": s.truth, "missed": s.missed, "extra": s.extra,
            "delay_p50_s": (p50 * 100.0).round() / 100.0, "delay_p90_s": (p90 * 100.0).round() / 100.0,
            "compute_load": (load * 1000.0).round() / 1000.0,
        }));
    }
    if let Some(i) = std::env::args().position(|a| a == "--save") {
        let name = std::env::args().nth(i + 1).expect("--save NAME");
        let path = root.join("training").join(format!("count_benchmark_{name}.json"));
        std::fs::write(&path, serde_json::to_string_pretty(&report).unwrap()).unwrap();
        println!("saved {}", path.display());
    }
}

pub fn arg(name: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}
