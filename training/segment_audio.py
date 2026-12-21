"""
TasbeehPlus - Offline Audio Segmentation & Dataset Preparation Script
Uses FFmpeg + Silero VAD (via sherpa-onnx) + Whisper-guided repetition alignment
to turn raw recordings in training/raw_audio into a clean Whisper fine-tuning dataset.
"""

from __future__ import annotations

import json
import math
import os
import random
import re
import subprocess
import sys
from pathlib import Path
from typing import Any

import numpy as np
import sherpa_onnx
import soundfile as sf
import whisper


PROJECT_ROOT = Path(__file__).resolve().parent.parent
CONFIG_PATH = PROJECT_ROOT / "training" / "config.json"

SALAT_VARIATIONS = [
    "اللهم صل على سيدنا محمد",
    "اللهم صل وسلم على نبينا محمد",
    "اللهم صل على سيدنا محمد وعلى آله وصحبه وسلم",
    "اللهم صل على محمد وعلى آله وصحبه وسلم",
    "صلى الله على سيدنا محمد",
    "صلى الله عليه وسلم",
]


def load_config() -> dict[str, Any]:
    with open(CONFIG_PATH, "r", encoding="utf-8") as f:
        return json.load(f)


def normalize_ar(text: str) -> str:
    text = re.sub(r"[\u064B-\u065F\u0670\u0640]", "", text)
    text = re.sub(r"[إأآا]", "ا", text)
    text = text.replace("ى", "ي").replace("ة", "ه")
    text = re.sub(r"[^\u0621-\u064A\s]", " ", text)
    return re.sub(r"\s+", " ", text).strip()


def convert_to_16k_wav(src: Path, dst: Path, sample_rate: int = 16000) -> None:
    dst.parent.mkdir(parents=True, exist_ok=True)
    cmd = [
        "ffmpeg",
        "-y",
        "-i",
        str(src),
        "-ac",
        "1",
        "-ar",
        str(sample_rate),
        "-sample_fmt",
        "s16",
        str(dst),
    ]
    proc = subprocess.run(cmd, capture_output=True, text=True)
    if proc.returncode != 0:
        raise RuntimeError(f"FFmpeg failed on {src.name}: {proc.stderr}")


def run_silero_vad(
    samples: np.ndarray,
    sample_rate: int,
    vad_model_path: Path,
    threshold: float,
    min_silence_s: float,
    min_speech_s: float,
    pad_s: float,
) -> tuple[list[tuple[int, int]], list[tuple[int, int]]]:
    """Return (speech_ranges, non_speech_ranges) as sample index tuples."""
    config = sherpa_onnx.VadModelConfig()
    config.silero_vad.model = str(vad_model_path)
    config.silero_vad.threshold = float(threshold)
    config.silero_vad.min_silence_duration = float(min_silence_s)
    config.silero_vad.min_speech_duration = float(min_speech_s)
    config.silero_vad.window_size = 512
    config.sample_rate = sample_rate

    vad = sherpa_onnx.VoiceActivityDetector(config, buffer_size_in_seconds=60.0)
    window_size = config.silero_vad.window_size

    speech_ranges: list[tuple[int, int]] = []
    offset = 0
    total = len(samples)

    while offset + window_size <= total:
        vad.accept_waveform(samples[offset : offset + window_size])
        offset += window_size
        while not vad.empty():
            seg = vad.front
            start = max(0, seg.start - int(pad_s * sample_rate))
            end = min(total, seg.start + len(seg.samples) + int(pad_s * sample_rate))
            speech_ranges.append((start, end))
            vad.pop()

    vad.flush()
    while not vad.empty():
        seg = vad.front
        start = max(0, seg.start - int(pad_s * sample_rate))
        end = min(total, seg.start + len(seg.samples) + int(pad_s * sample_rate))
        speech_ranges.append((start, end))
        vad.pop()

    # Merge overlapping ranges
    speech_ranges.sort()
    merged: list[tuple[int, int]] = []
    for s, e in speech_ranges:
        if merged and s <= merged[-1][1]:
            merged[-1] = (merged[-1][0], max(merged[-1][1], e))
        else:
            merged.append((s, e))

    # Extract non-speech gaps (>= 0.6s) for noise/negative samples
    gaps: list[tuple[int, int]] = []
    cursor = 0
    min_gap = int(0.6 * sample_rate)
    for s, e in merged:
        if s - cursor >= min_gap:
            gaps.append((cursor, s))
        cursor = e
    if total - cursor >= min_gap:
        gaps.append((cursor, total))

    return merged, gaps


def estimate_repetition_count(
    decoded_text: str,
    canonical_text: str,
    duration_sec: float,
) -> int:
    """Combine Whisper decoded text with acoustic duration bounds.
    Base Whisper often suppresses identical consecutive repetitions, so for
    multi-second bursts (>= 2.2s) we trust acoustic pacing (~1.15s per dhikr).
    """
    norm_decoded = normalize_ar(decoded_text)
    norm_canon = normalize_ar(canonical_text)
    canon_words = norm_canon.split()

    exact_hits = len(re.findall(re.escape(norm_canon), norm_decoded))
    first_word_hits = len(re.findall(re.escape(canon_words[0]), norm_decoded)) if canon_words else 0
    text_hits = max(exact_hits, first_word_hits)

    max_by_dur = max(1, int(math.ceil(duration_sec / 0.75)))
    approx_by_dur = max(1, int(round(duration_sec / 1.15)))

    if duration_sec >= 2.2:
        return max(1, min(max(text_hits, approx_by_dur), max_by_dur))

    if text_hits >= 1:
        return max(1, min(text_hits, max_by_dur))
    return 1


def match_salat_transcript(decoded_text: str) -> str:
    """Snap noisy base Whisper Arabic output to exact Salat phrases (supports repeated phrases)."""
    norm = normalize_ar(decoded_text)
    if not norm:
        return SALAT_VARIATIONS[0]

    # Split if repeated twice in one burst
    parts = re.split(r"(?=اللهم صل|صلي الله|صل الله)", norm)
    parts = [p.strip() for p in parts if len(p.strip()) >= 6]
    if not parts:
        parts = [norm]

    matched: list[str] = []
    for part in parts:
        best_phrase = SALAT_VARIATIONS[0]
        best_score = -1.0
        part_tokens = set(part.split())
        for candidate in SALAT_VARIATIONS:
            cand_tokens = set(normalize_ar(candidate).split())
            inter = len(part_tokens & cand_tokens)
            union = max(1, len(part_tokens | cand_tokens))
            score = inter / union
            if score > best_score:
                best_score = score
                best_phrase = candidate
        matched.append(best_phrase)

    return " ".join(matched)


def speed_perturb(samples: np.ndarray, factor: float) -> np.ndarray:
    if abs(factor - 1.0) < 1e-3:
        return samples.copy()
    new_len = max(160, int(len(samples) / factor))
    old_idx = np.linspace(0, len(samples) - 1, num=len(samples), dtype=np.float32)
    new_idx = np.linspace(0, len(samples) - 1, num=new_len, dtype=np.float32)
    return np.interp(new_idx, old_idx, samples).astype(np.float32)


def mix_noise(clean: np.ndarray, noise_pool: list[np.ndarray], snr_db: float, rng: random.Random) -> np.ndarray:
    if not noise_pool:
        noise = np.random.normal(0, 0.005, size=len(clean)).astype(np.float32)
    else:
        n = rng.choice(noise_pool)
        if len(n) < len(clean):
            reps = int(math.ceil(len(clean) / max(1, len(n))))
            n = np.tile(n, reps)
        start = rng.randint(0, max(0, len(n) - len(clean)))
        noise = n[start : start + len(clean)].astype(np.float32)

    clean_rms = float(np.sqrt(np.mean(clean**2) + 1e-9))
    noise_rms = float(np.sqrt(np.mean(noise**2) + 1e-9))
    target_noise_rms = clean_rms / (10.0 ** (snr_db / 20.0))
    scaled_noise = noise * (target_noise_rms / noise_rms)
    mixed = clean + scaled_noise
    peak = float(np.max(np.abs(mixed)) + 1e-9)
    if peak > 0.98:
        mixed = mixed * (0.98 / peak)
    return mixed.astype(np.float32)


def main() -> None:
    cfg = load_config()
    rng = random.Random(cfg["training"]["seed"])
    np.random.seed(cfg["training"]["seed"])

    raw_dir = PROJECT_ROOT / cfg["paths"]["raw_audio_dir"]
    seg_dir = PROJECT_ROOT / cfg["paths"]["segments_dir"]
    converted_dir = seg_dir / "converted"
    clips_dir = seg_dir / "clips"
    aug_dir = seg_dir / "augmented"
    vad_model = PROJECT_ROOT / cfg["paths"]["vad_model_path"]

    for d in (converted_dir, clips_dir, aug_dir):
        if d.exists():
            for existing_file in d.glob("*.wav"):
                existing_file.unlink(missing_ok=True)
        d.mkdir(parents=True, exist_ok=True)

    if not vad_model.exists():
        raise FileNotFoundError(f"Silero VAD model missing at {vad_model}. Run scripts/download-models.ps1 first.")

    sr = int(cfg["audio"]["sample_rate"])
    audio_files = sorted(
        [p for p in raw_dir.iterdir() if p.is_file() and p.suffix.lower() in {".ogg", ".wav", ".mp3", ".m4a", ".flac"}]
    )
    if not audio_files:
        raise RuntimeError(f"No audio files found in {raw_dir}")

    print(f"[INFO] Loading base Whisper ('{cfg['training']['base_model']}') for initial alignment...")
    align_model = whisper.load_model(cfg["training"]["base_model"])

    known_labels: dict[str, dict[str, Any]] = cfg["dataset"]["known_file_labels"]
    base_records: list[dict[str, Any]] = []
    noise_pool: list[np.ndarray] = []

    for audio_file in audio_files:
        stem = audio_file.stem.strip()
        label_info = known_labels.get(stem)
        if label_info is None:
            # Match by normalized stem if minor spelling difference
            norm_stem = normalize_ar(stem)
            for k, v in known_labels.items():
                if normalize_ar(k) == norm_stem:
                    label_info = v
                    break

        is_negative_file = label_info is None and any(
            tok in stem.lower() for tok in ("noise", "normal", "negative", "عادي", "ضوضاء")
        )
        dhikr_key = label_info["dhikr_key"] if label_info else ("noise" if is_negative_file else re.sub(r"\W+", "_", stem))
        canonical = label_info["canonical_text"] if label_info else stem
        use_alignment = bool(label_info.get("use_base_whisper_alignment", False)) if label_info else True

        wav_path = converted_dir / f"{dhikr_key}.wav"
        convert_to_16k_wav(audio_file, wav_path, sample_rate=sr)

        samples, file_sr = sf.read(str(wav_path), dtype="float32")
        if samples.ndim > 1:
            samples = samples.mean(axis=1)
        assert file_sr == sr

        speech_ranges, gaps = run_silero_vad(
            samples=samples,
            sample_rate=sr,
            vad_model_path=vad_model,
            threshold=cfg["audio"]["vad_threshold"],
            min_silence_s=cfg["audio"]["min_silence_duration_ms"] / 1000.0,
            min_speech_s=cfg["audio"]["min_speech_duration_ms"] / 1000.0,
            pad_s=cfg["audio"]["speech_pad_ms"] / 1000.0,
        )

        print(f"[FILE] {audio_file.name} -> {len(speech_ranges)} speech segments, {len(gaps)} non-speech gaps")

        for g_idx, (gs, ge) in enumerate(gaps):
            gap_audio = samples[gs:ge]
            if float(np.sqrt(np.mean(gap_audio**2))) > 0.002:
                noise_pool.append(gap_audio)
                if len(gap_audio) >= int(0.8 * sr) and len(gap_audio) <= int(4.0 * sr):
                    noise_clip = clips_dir / f"{dhikr_key}_noise_{g_idx:03d}.wav"
                    sf.write(str(noise_clip), gap_audio, sr, subtype="PCM_16")
                    base_records.append(
                        {
                            "audio": str(noise_clip.relative_to(PROJECT_ROOT)).replace("\\", "/"),
                            "text": "",
                            "dhikr_key": "silence_or_noise",
                            "duration_sec": round(len(gap_audio) / sr, 3),
                            "is_augmented": False,
                            "source_file": audio_file.name,
                        }
                    )

        prompt_hint = "، ".join(SALAT_VARIATIONS) if dhikr_key == "salat_ala_nabi" else canonical
        for idx, (s, e) in enumerate(speech_ranges):
            clip = samples[s:e]
            dur = len(clip) / sr
            if dur < 0.25 or dur > float(cfg["audio"]["max_segment_duration_sec"]):
                continue

            clip_path = clips_dir / f"{dhikr_key}_{idx:03d}.wav"
            sf.write(str(clip_path), clip, sr, subtype="PCM_16")

            if is_negative_file:
                # Never train on garbled auto-ASR output for casual/background speech;
                # add to noise pool and keep clean empty label. Real general Arabic transcripts
                # come from the verified external datasets (MASC-Arabic, SADA22, Common Voice 18).
                noise_pool.append(clip)
                transcript = ""
            else:
                res = align_model.transcribe(
                    str(clip_path),
                    language="ar",
                    initial_prompt=prompt_hint,
                    fp16=False,
                    condition_on_previous_text=False,
                )
                raw_text = res.get("text", "").strip()
                if use_alignment and dhikr_key == "salat_ala_nabi":
                    transcript = match_salat_transcript(raw_text)
                elif label_info is not None:
                    reps = estimate_repetition_count(raw_text, canonical, dur)
                    transcript = " ".join([canonical] * reps)
                else:
                    transcript = raw_text or canonical

            print(f"   [{idx:02d}] {dur:4.2f}s | {transcript or '(negative/non-dhikr)'}")
            base_records.append(
                {
                    "audio": str(clip_path.relative_to(PROJECT_ROOT)).replace("\\", "/"),
                    "text": transcript,
                    "dhikr_key": "negative_speech" if is_negative_file else dhikr_key,
                    "duration_sec": round(dur, 3),
                    "is_augmented": False,
                    "source_file": audio_file.name,
                }
            )

    # Create augmented training copies for robustness (whisper-like lower gain, speed variation, keyboard noise)
    aug_records: list[dict[str, Any]] = []
    copies = int(cfg["dataset"]["augmentation_copies_per_segment"])
    speed_factors = [float(x) for x in cfg["dataset"]["speed_factors"]]
    gain_min, gain_max = [float(x) for x in cfg["dataset"]["gain_db_range"]]
    snr_min, snr_max = [float(x) for x in cfg["dataset"]["noise_snr_db_range"]]

    for rec in base_records:
        if rec["dhikr_key"] in {"silence_or_noise", "negative_speech"}:
            continue
        clip_path = PROJECT_ROOT / rec["audio"]
        samples, _ = sf.read(str(clip_path), dtype="float32")

        for c in range(copies):
            factor = speed_factors[c % len(speed_factors)]
            aug = speed_perturb(samples, factor)
            gain_db = rng.uniform(gain_min, gain_max)
            aug = aug * (10.0 ** (gain_db / 20.0))
            if c % 2 == 1:
                snr_db = rng.uniform(snr_min, snr_max)
                aug = mix_noise(aug, noise_pool, snr_db, rng)
            aug = np.clip(aug, -0.98, 0.98).astype(np.float32)

            out_name = f"{clip_path.stem}_aug{c}.wav"
            out_path = aug_dir / out_name
            sf.write(str(out_path), aug, sr, subtype="PCM_16")
            aug_records.append(
                {
                    "audio": str(out_path.relative_to(PROJECT_ROOT)).replace("\\", "/"),
                    "text": rec["text"],
                    "dhikr_key": rec["dhikr_key"],
                    "duration_sec": round(len(aug) / sr, 3),
                    "is_augmented": True,
                    "source_file": rec["source_file"],
                }
            )

    # Load external Arabic speech + mined real dhikr + multi-voice TTS dhikr if available
    ext_manifest = PROJECT_ROOT / cfg["paths"].get("external_data_dir", "training/external_data") / "external_manifest.jsonl"
    external_records: list[dict[str, Any]] = []
    if ext_manifest.exists():
        with open(ext_manifest, "r", encoding="utf-8") as f:
            for line in f:
                line = line.strip()
                if not line:
                    continue
                rec = json.loads(line)
                audio_file_path = PROJECT_ROOT / rec["audio"]
                if audio_file_path.exists():
                    rec.setdefault("is_augmented", False)
                    external_records.append(rec)
        print(f"[EXTERNAL] Loaded {len(external_records)} external records from {ext_manifest}", flush=True)

        # Add 1 microphone-realism augmented copy (room noise + gain variation) for priority TTS dhikrs
        for rec in external_records:
            if rec.get("category") == "tts_dhikr" and rec.get("split_hint") != "val" and rec.get("dhikr_key") in {"astaghfirullah", "la_ilaha_illa_allah"}:
                clip_path = PROJECT_ROOT / rec["audio"]
                samples, _ = sf.read(str(clip_path), dtype="float32")
                factor = rng.choice(speed_factors)
                aug = speed_perturb(samples, factor)
                gain_db = rng.uniform(gain_min, gain_max)
                aug = aug * (10.0 ** (gain_db / 20.0))
                snr_db = rng.uniform(snr_min, snr_max)
                aug = mix_noise(aug, noise_pool, snr_db, rng)
                aug = np.clip(aug, -0.98, 0.98).astype(np.float32)

                out_path = aug_dir / f"{clip_path.stem}_micaug.wav"
                sf.write(str(out_path), aug, sr, subtype="PCM_16")
                aug_records.append(
                    {
                        "audio": str(out_path.relative_to(PROJECT_ROOT)).replace("\\", "/"),
                        "text": rec["text"],
                        "dhikr_key": rec["dhikr_key"],
                        "category": "tts_dhikr_aug",
                        "split_hint": "train",
                        "duration_sec": round(len(aug) / sr, 3),
                        "is_augmented": True,
                        "source_file": rec.get("source_file", "external"),
                    }
                )

    all_records = base_records + aug_records + external_records
    rng.shuffle(all_records)

    # Build a balanced validation set covering:
    # 1. User's own dhikr clips (15%)
    # 2. User's own casual everyday speech clips (up to 3)
    # 3. Held-out unseen TTS voices for all 6 dhikrs (split_hint == "val")
    # 4. Held-out real human general Arabic speech (30 clips)
    val_audio_set: set[str] = set()

    pos_base = [r for r in base_records if r["dhikr_key"] not in {"silence_or_noise", "negative_speech"}]
    rng.shuffle(pos_base)
    val_count = max(2, int(len(pos_base) * 0.15))
    val_audio_set.update(r["audio"] for r in pos_base[:val_count])

    neg_base = [r for r in base_records if r["dhikr_key"] == "negative_speech"]
    rng.shuffle(neg_base)
    val_audio_set.update(r["audio"] for r in neg_base[: min(3, max(1, len(neg_base) // 3))])

    ext_val_tts = [r for r in external_records if r.get("split_hint") == "val"]
    val_audio_set.update(r["audio"] for r in ext_val_tts)

    ext_general = [r for r in external_records if r.get("category") == "general_arabic"]
    rng.shuffle(ext_general)
    val_audio_set.update(r["audio"] for r in ext_general[: min(30, len(ext_general) // 20)])

    # Exclude any augmented children of held-out user base clips from train
    val_base_stems = {Path(a).stem for a in val_audio_set}
    train_records = [
        r
        for r in all_records
        if r["audio"] not in val_audio_set
        and not (r.get("is_augmented") and any(Path(r["audio"]).stem.startswith(st + "_aug") for st in val_base_stems))
    ]
    val_records = [r for r in all_records if r["audio"] in val_audio_set]

    def write_jsonl(path: Path, rows: list[dict[str, Any]]) -> None:
        with open(path, "w", encoding="utf-8") as f:
            for r in rows:
                f.write(json.dumps(r, ensure_ascii=False) + "\n")

    write_jsonl(seg_dir / "manifest_all.jsonl", all_records)
    write_jsonl(seg_dir / "train.jsonl", train_records)
    write_jsonl(seg_dir / "val.jsonl", val_records)

    print(
        f"[DONE] Base clips: {len(base_records)} | External: {len(external_records)} | "
        f"Augmented: {len(aug_records)} | Train: {len(train_records)} | Val: {len(val_records)}",
        flush=True,
    )


if __name__ == "__main__":
    main()
