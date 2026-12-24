"""
Generates a strictly held-out ZERO-SHOT evaluation dataset of 5 brand-new
Islamic Adhkar that are NEVER seen during training.

Used to prove (before and after universal training) that ANY new dhikr added
by any user achieves near-identical accuracy to built-in Adhkar without retraining.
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
OUT_DIR = PROJECT_ROOT / "training" / "zeroshot_eval"
MANIFEST_PATH = OUT_DIR / "zeroshot_manifest.jsonl"

ZEROSHOT_ADHKAR = {
    "hasbunallah": [
        "حسبنا الله ونعم الوكيل",
        "حسبنا الله ونعم الوكيل، حسبنا الله ونعم الوكيل",
    ],
    "ya_hayyu_ya_qayyum": [
        "يا حي يا قيوم برحمتك أستغيث",
        "يا حي يا قيوم برحمتك أستغيث، أصلح لي شأني كله",
    ],
    "subhanallah_wabihamdihi": [
        "سبحان الله وبحمده، سبحان الله العظيم",
        "سبحان الله وبحمده",
    ],
    "dua_yunus": [
        "لا إله إلا أنت سبحانك إني كنت من الظالمين",
    ],
    "allahumma_innaka_afuww": [
        "اللهم إنك عفو تحب العفو فاعف عني",
    ],
}

VOICES = [
    "ar-SY-LaithNeural",
    "ar-SA-HamedNeural",
    "ar-JO-SanaNeural",
    "ar-YE-SalehNeural",
]
RATES = ["+0%", "+14%"]


async def synth(phrase: str, voice: str, rate: str, wav_path: Path) -> float | None:
    if wav_path.exists() and wav_path.stat().st_size > 1000:
        audio, sr = sf.read(str(wav_path), dtype="float32")
        return len(audio) / float(sr)

    for _ in range(2):
        try:
            comm = edge_tts.Communicate(phrase, voice=voice, rate=rate)
            mp3 = bytearray()
            async for chunk in comm.stream():
                if chunk["type"] == "audio":
                    mp3.extend(chunk["data"])
            if not mp3:
                continue
            proc = subprocess.run(
                [
                    "ffmpeg",
                    "-y",
                    "-hide_banner",
                    "-loglevel",
                    "error",
                    "-i",
                    "pipe:0",
                    "-ar",
                    "16000",
                    "-ac",
                    "1",
                    "-f",
                    "s16le",
                    "pipe:1",
                ],
                input=bytes(mp3),
                capture_output=True,
                check=True,
            )
            samples = np.frombuffer(proc.stdout, dtype=np.int16).astype(np.float32) / 32768.0
            sf.write(str(wav_path), samples, 16000, subtype="PCM_16")
            return len(samples) / 16000.0
        except Exception as exc:
            print(f"[WARN] Retry {voice} {rate} '{phrase}': {exc}")
            await asyncio.sleep(0.5)
    return None


async def main() -> None:
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    sem = asyncio.Semaphore(4)
    records = []

    async def worker(key: str, phrase: str, voice: str, rate: str):
        h = hashlib.md5(f"{key}|{phrase}|{voice}|{rate}".encode("utf-8")).hexdigest()[:10]
        fname = f"zs_{key}_{h}.wav"
        wav_path = OUT_DIR / fname
        async with sem:
            dur = await synth(phrase, voice, rate, wav_path)
        if dur and dur >= 0.4:
            records.append(
                {
                    "audio": f"training/zeroshot_eval/{fname}",
                    "text": phrase,
                    "dhikr_key": key,
                    "category": "zeroshot_dhikr",
                    "duration_sec": round(dur, 3),
                    "voice": voice,
                    "rate": rate,
                }
            )

    tasks = []
    for key, phrases in ZEROSHOT_ADHKAR.items():
        for phrase in phrases:
            for voice in VOICES:
                for rate in RATES:
                    tasks.append(worker(key, phrase, voice, rate))

    await asyncio.gather(*tasks)
    with open(MANIFEST_PATH, "w", encoding="utf-8") as f:
        for r in records:
            f.write(json.dumps(r, ensure_ascii=False) + "\n")
    print(f"[OK] Generated {len(records)} strictly held-out Zero-Shot Adhkar clips -> {MANIFEST_PATH}")


if __name__ == "__main__":
    asyncio.run(main())
