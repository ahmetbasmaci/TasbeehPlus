"""
Builds the repeat-count evaluation set (training/count_eval/) used by the Rust `count_bench` example.

Every positive clip has an exact known count AND the end time of every repetition, so the benchmark can
measure what the older recall benchmark never did: "is the NUMBER right?" and "how late does each count appear?".

Source voices are held-out clips only (training/segments/val.jsonl), never clips used for training.
Tempo is changed with ffmpeg `atempo` (pitch-preserving), which stays intelligible unlike a phase vocoder.
"""

from __future__ import annotations

import json
import shutil
import subprocess
import sys
from pathlib import Path

import librosa
import numpy as np
import soundfile as sf

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "training" / "count_eval"
SR = 16000
REPS = 6
CORE = {"astaghfirullah", "subhanallah", "alhamdulillah", "allahuakbar", "la_ilaha_illa_allah"}
# Manifest says one repetition, but the recording holds two.
MISLABELED = {"alhamdulillah_001.wav"}
# The user's own continuous recordings. Totals on which the fine-tuned and the original model agree;
# recordings without a trustworthy total are left out until someone counts them by ear.
REAL_TOTALS = {"الله اكبر": ("allahuakbar", 15), "سبحان الله": ("subhanallah", 19), "لا إله إلا الله": ("la_ilaha_illa_allah", 24)}
REAL_SPEECH = "كلام يومي عادي"
NEGATIVE = {"general_arabic", "negative_speech"}
DHIKR_WORDS = ("استغفر", "أستغفر", "سبحان", "الحمد", "أكبر", "اكبر", "إله إلا", "اله الا", "صل على", "صلى الله", "حول ولا", "اغفر")


def load(path: Path) -> np.ndarray:
    audio, sr = sf.read(str(path), dtype="float32")
    if audio.ndim > 1:
        audio = audio.mean(axis=1)
    return audio if sr == SR else librosa.resample(audio, orig_sr=sr, target_sr=SR)


def tempo(audio: np.ndarray, rate: float) -> np.ndarray:
    if rate == 1.0:
        return audio
    cmd = ["ffmpeg", "-v", "error", "-f", "f32le", "-ar", str(SR), "-ac", "1", "-i", "-",
           "-af", f"atempo={rate}", "-f", "f32le", "-ar", str(SR), "-ac", "1", "-"]
    raw = subprocess.run(cmd, input=audio.astype(np.float32).tobytes(), stdout=subprocess.PIPE, check=True).stdout
    return np.frombuffer(raw, dtype=np.float32).copy()


def read_jsonl(path: Path) -> list[dict]:
    return [json.loads(line) for line in open(path, encoding="utf-8") if line.strip()]


def main() -> None:
    sys.stdout.reconfigure(encoding="utf-8")
    if not shutil.which("ffmpeg"):
        raise SystemExit("ffmpeg is required on PATH")
    OUT.mkdir(parents=True, exist_ok=True)
    rng = np.random.default_rng(7)
    rows: list[dict] = []

    def room(n: int) -> np.ndarray:
        return rng.normal(0, 0.0004, n).astype(np.float32)

    def save(name: str, suite: str, parts: list[tuple[np.ndarray, str | None]], gap: float = 0.0, snr: float | None = None):
        """parts = [(audio, dhikr_key or None)]; each keyed part is one repetition."""
        chunks, events, pos = [room(SR // 2)], [], SR // 2
        for i, (audio, key) in enumerate(parts):
            if i and gap:
                chunks.append(np.zeros(int(gap * SR), np.float32))
                pos += int(gap * SR)
            chunks.append(audio)
            pos += len(audio)
            if key:
                events.append({"key": key, "end": round(pos / SR, 3)})
        chunks.append(room(SR))
        wav = np.concatenate(chunks)
        if snr is not None:
            # Fan-like noise: low-passed white noise at the requested SNR, over the entire clip.
            noise = np.convolve(rng.normal(0, 1, len(wav)), np.ones(6) / 6, mode="same").astype(np.float32)
            speech_rms = np.sqrt(np.mean(np.concatenate([p[0] for p in parts]) ** 2))
            noise *= speech_rms / (np.sqrt(np.mean(noise**2)) * 10 ** (snr / 20))
            wav = wav + noise
        peak = np.abs(wav).max()
        if peak > 0.98:
            wav = wav * (0.98 / peak)
        sf.write(str(OUT / f"{name}.wav"), wav, SR, subtype="PCM_16")
        rows.append({"file": f"{name}.wav", "suite": suite, "events": events, "seconds": round(len(wav) / SR, 2)})

    val = read_jsonl(ROOT / "training/segments/val.jsonl")
    singles = []
    for row in val:
        path = ROOT / row["audio"]
        words = row["text"].split()
        half = len(words) // 2
        repeated = half and words[:half] == words[half : 2 * half]
        if row["dhikr_key"] in CORE and not repeated and len(words) <= 4 and path.name not in MISLABELED:
            audio, _ = librosa.effects.trim(load(path), top_db=30)
            singles.append((row["dhikr_key"], path.stem, audio))

    fast: dict[tuple[str, float], np.ndarray] = {}
    for rate in (1.0, 1.3, 1.6, 2.0):
        for key, stem, audio in singles:
            clip = fast[(stem, rate)] = tempo(audio, rate)
            save(f"glued_{rate}_{stem}", f"glued_x{rate}", [(clip, key)] * REPS)

    for i, (key, stem, _) in enumerate(singles):
        clip = fast[(stem, 1.3)]
        save(f"pause_{stem}", "short_pauses", [(clip, key)] * REPS, gap=(0.12, 0.25, 0.45)[i % 3])
        if i % 2 == 0:
            save(f"noise10_{stem}", "fan_noise_10db", [(clip, key)] * REPS, snr=10)
            save(f"noise3_{stem}", "fan_noise_3db", [(clip, key)] * REPS, snr=3)
            save(f"noise0_{stem}", "fan_noise_0db", [(clip, key)] * REPS, snr=0)

    by_key: dict[str, str] = {}
    for key, stem, _ in singles:
        by_key.setdefault(key, stem)
    order = ["subhanallah", "alhamdulillah", "allahuakbar", "la_ilaha_illa_allah", "astaghfirullah"]
    mixed = [(fast[(by_key[k], 1.3)], k) for k in order for _ in range(3)]
    save("mixed_blocks", "mixed", mixed)
    save("mixed_interleaved", "mixed", [mixed[(j * 3) % 15 + (j * 3) // 15] for j in range(15)])
    for key in ("astaghfirullah", "subhanallah"):
        save(f"long_{key}", "long_33", [(fast[(by_key[key], 1.3)], key)] * 33)

    # A well-known dhikr that is not being tracked must count nothing. Run with a --wird without hawqala.
    for row in val:
        if row["dhikr_key"] == "hawqala":
            audio, _ = librosa.effects.trim(load(ROOT / row["audio"]), top_db=30)
            save(f"untracked_{Path(row['audio']).stem}", "untracked_dhikr", [(audio, None)] * 3, gap=0.3)

    # Kept at the original 48 kHz so the app's resampler is exercised too.
    raw_dir = ROOT / "training/raw_audio"
    for stem, total in [*REAL_TOTALS.items(), (REAL_SPEECH, None)]:
        src = raw_dir / f"{stem}.ogg"
        if not src.exists():
            continue
        name = f"real_{total[0] if total else 'speech'}.wav"
        subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", str(src), "-ac", "1", "-c:a", "pcm_s16le",
                        "-map_metadata", "-1", "-fflags", "+bitexact", str(OUT / name)], check=True)
        rows.append({
            "file": name,
            "suite": "real_voice" if total else "real_speech",
            "events": [{"key": total[0], "end": None}] * total[1] if total else [],
            "seconds": round(sf.info(str(OUT / name)).duration, 2),
        })

    negatives = [r for r in read_jsonl(ROOT / "training/segments/manifest_all.jsonl")
                 if r["dhikr_key"] in NEGATIVE and not any(w in r.get("text", "") for w in DHIKR_WORDS)]
    val_audio = {r["audio"] for r in val}
    negatives.sort(key=lambda r: (r["audio"] not in val_audio, r["audio"]))
    hard = [r for r in read_jsonl(ROOT / "training/external_data/hard_negatives/hard_negatives_manifest.jsonl")
            if r.get("split") == "val" and not any(w in r.get("text", "") for w in DHIKR_WORDS)]
    pool = hard + negatives
    seconds, i = 0.0, 0
    for row in pool:
        if seconds > 240:
            break
        path = ROOT / row["audio"]
        if path.exists():
            audio = load(path)
            save(f"neg_{i:03d}", "everyday_speech", [(audio, None)])
            seconds += len(audio) / SR
            i += 1

    with open(OUT / "manifest.jsonl", "w", encoding="utf-8") as f:
        for row in rows:
            f.write(json.dumps(row, ensure_ascii=False) + "\n")
    total = sum(r["seconds"] for r in rows)
    print(f"{len(singles)} held-out voices -> {len(rows)} clips, {total / 60:.1f} min, {sum(len(r['events']) for r in rows)} counted repetitions")


if __name__ == "__main__":
    main()
