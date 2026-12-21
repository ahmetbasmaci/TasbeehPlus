"""
Generates multi-voice Arabic neural TTS Hard Negative clips for everyday
conversational expressions containing the word 'الله' (e.g. والله، إن شاء الله،
ما شاء الله، بسم الله، يا الله، الله يعطيك العافية، الله يسلمك...).

Splits voices strictly between train voices and unseen validation voices so we
verify real zero-FP generalization on unseen speakers.
"""

from __future__ import annotations

import asyncio
import hashlib
import json
import subprocess
import sys
from pathlib import Path

import edge_tts
import numpy as np
import soundfile as sf

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")

PROJECT_ROOT = Path(__file__).resolve().parent.parent
OUT_DIR = PROJECT_ROOT / "training" / "external_data" / "hard_negatives"
MANIFEST_PATH = OUT_DIR / "hard_negatives_manifest.jsonl"

HARD_NEGATIVE_PHRASES = [
    "والله",
    "والله العظيم",
    "والله ما بعرف",
    "والله عن جد",
    "إن شاء الله",
    "إن شاء الله بكرا",
    "إن شاء الله خير",
    "ما شاء الله",
    "ما شاء الله تبارك الله",
    "بسم الله",
    "بسم الله الرحمن الرحيم",
    "يا الله",
    "يا الله شو هاد",
    "بإذن الله",
    "الله يعطيك العافية",
    "الله يسلمك",
    "الله يخليك",
    "الله يحفظك",
    "الله يوفقك",
    "الله يهديك",
    "الله يرحمه",
    "الله أعلم",
    "بارك الله فيك",
    "حياك الله",
    "في أمان الله",
    "توكلنا على الله",
    "لا بالله",
    "على بركة الله",
]

TRAIN_VOICES = [
    "ar-SY-LaithNeural",
    "ar-SY-AmanyNeural",
    "ar-LB-RamiNeural",
    "ar-JO-TaimNeural",
    "ar-SA-HamedNeural",
    "ar-EG-ShakirNeural",
]

VAL_VOICES = [
    "ar-YE-SalehNeural",
    "ar-OM-AbdullahNeural",
]

RATES = ["-8%", "+0%", "+14%"]


async def synth_clip(phrase: str, voice: str, rate: str, wav_path: Path) -> float | None:
    if wav_path.exists():
        audio, sr = sf.read(str(wav_path), dtype="float32")
        return len(audio) / float(sr)

    try:
        comm = edge_tts.Communicate(phrase, voice=voice, rate=rate)
        mp3_buf = bytearray()
        async for chunk in comm.stream():
            if chunk["type"] == "audio":
                mp3_buf.extend(chunk["data"])
        if not mp3_buf:
            return None
        proc = subprocess.run(
            ["ffmpeg", "-y", "-hide_banner", "-loglevel", "error", "-i", "pipe:0", "-ar", "16000", "-ac", "1", "-f", "s16le", "pipe:1"],
            input=bytes(mp3_buf),
            capture_output=True,
            check=True,
        )
        samples = np.frombuffer(proc.stdout, dtype=np.int16).astype(np.float32) / 32768.0
        sf.write(str(wav_path), samples, 16000, subtype="PCM_16")
        return len(samples) / 16000.0
    except Exception as exc:
        print(f"[WARN] Failed {voice} {rate} '{phrase}': {exc}")
        return None


async def main():
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    sem = asyncio.Semaphore(6)
    records = []

    async def worker(phrase: str, voice: str, rate: str, split: str):
        key_hash = hashlib.md5(f"{phrase}|{voice}|{rate}".encode("utf-8")).hexdigest()[:10]
        fname = f"hn_{split}_{key_hash}.wav"
        wav_path = OUT_DIR / fname
        async with sem:
            dur = await synth_clip(phrase, voice, rate, wav_path)
        if dur is not None and dur >= 0.35:
            records.append(
                {
                    "audio": f"training/external_data/hard_negatives/{fname}",
                    "text": phrase,
                    "dhikr_key": "negative_speech",
                    "category": "allah_hard_negative",
                    "split": split,
                    "duration_sec": round(dur, 3),
                    "source_file": f"tts:{voice}",
                    "is_augmented": False,
                }
            )

    tasks = []
    # Train: 3 voices x 2 rates per phrase (~168 clips)
    for idx, phrase in enumerate(HARD_NEGATIVE_PHRASES):
        v1 = TRAIN_VOICES[idx % len(TRAIN_VOICES)]
        v2 = TRAIN_VOICES[(idx + 2) % len(TRAIN_VOICES)]
        v3 = TRAIN_VOICES[(idx + 4) % len(TRAIN_VOICES)]
        tasks.append(worker(phrase, v1, "+0%", "train"))
        tasks.append(worker(phrase, v2, "+14%", "train"))
        tasks.append(worker(phrase, v3, "-8%", "train"))
        # Unseen validation voice for every single phrase (28 unseen hard negative clips!)
        vv = VAL_VOICES[idx % len(VAL_VOICES)]
        tasks.append(worker(phrase, vv, "+0%", "val"))

    await asyncio.gather(*tasks)

    with open(MANIFEST_PATH, "w", encoding="utf-8") as f:
        for r in records:
            f.write(json.dumps(r, ensure_ascii=False) + "\n")

    n_train = sum(1 for r in records if r["split"] == "train")
    n_val = sum(1 for r in records if r["split"] == "val")
    print(f"Generated {len(records)} Allah Hard-Negative clips (train={n_train}, unseen_val={n_val})")


if __name__ == "__main__":
    asyncio.run(main())
