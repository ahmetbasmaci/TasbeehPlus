"""
Fetches ~300 diverse multi-reciter Quranic verse audio clips (tartil/murattal)
from EveryAyah.com + AlQuran.cloud (~12 MB total, finishes in ~20s) for universal
Arabic FastConformer fine-tuning.

Covers rich classical Arabic phonetics across 6 distinct reciters so ANY new
dhikr or dua added by any user works with high accuracy without retraining.
Strictly excludes any verse overlapping the 5 held-out Zero-Shot Adhkar.
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
import urllib.request
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path

import numpy as np
import soundfile as sf

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")

PROJECT_ROOT = Path(__file__).resolve().parent.parent
OUT_DIR = PROJECT_ROOT / "training" / "external_data" / "quran_tartil"
MANIFEST_PATH = OUT_DIR / "quran_manifest.jsonl"

RECITERS = [
    ("Alafasy_128kbps", "alafasy"),
    ("Husary_128kbps", "husary"),
    ("Minshawy_Murattal_128kbps", "minshawi"),
    ("Abdurrahmaan_As-Sudais_192kbps", "sudais"),
    ("Ghamadi_40kbps", "ghamadi"),
    ("Abdul_Basit_Murattal_192kbps", "abdulbasit"),
]

# Short-to-medium Surahs with rich classical Arabic vocabulary (strictly excluding Zero-Shot phrases)
SURAHS = [1, 87, 88, 89, 90, 91, 92, 93, 94, 95, 96, 97, 99, 100, 101, 102, 103, 104, 105, 106, 107, 108, 109, 110, 111, 112, 113, 114]

FORBIDDEN_NORM = [
    "حسبنا الله",
    "نعم الوكيل",
    "يا حي يا قيوم",
    "برحمتك استغيث",
    "لا اله الا انت سبحانك",
    "اني كنت من الظالمين",
    "انك عفو تحب العفو",
]

TARGET_COUNT = 300


def norm_ar(s: str) -> str:
    s = re.sub(r"[\u064B-\u065F\u0670\u0640]", "", s)
    s = re.sub(r"[إأآٱ]", "ا", s)
    s = s.replace("ى", "ي").replace("ة", "ه")
    return re.sub(r"\s+", " ", s).strip()


def fetch_surah_ayahs(surah: int) -> list[tuple[int, int, str]]:
    # quran-simple-clean has clean standard Arabic spelling matching FastConformer tokens
    url = f"https://api.alquran.cloud/v1/surah/{surah}/quran-simple-clean"
    req = urllib.request.Request(url, headers={"User-Agent": "TasbeehPlus/3.0"})
    with urllib.request.urlopen(req, timeout=20) as r:
        data = json.loads(r.read().decode("utf-8"))
    out = []
    for a in data.get("data", {}).get("ayahs", []):
        num = int(a["numberInSurah"])
        txt = (a.get("text") or "").strip()
        # Strip leading Basmala attached to ayah 1 in surahs other than Al-Fatiha
        if surah != 1 and num == 1 and txt.startswith("بسم الله الرحمن الرحيم "):
            txt = txt[len("بسم الله الرحمن الرحيم "):].strip()
        if not txt:
            continue
        nt = norm_ar(txt)
        if any(bad in nt for bad in FORBIDDEN_NORM):
            continue
        out.append((surah, num, txt))
    return out


def download_ayah(reciter_dir: str, tag: str, surah: int, ayah: int, text: str) -> dict | None:
    fname = f"q_{tag}_{surah:03d}{ayah:03d}.wav"
    wav_path = OUT_DIR / fname
    if wav_path.exists() and wav_path.stat().st_size > 2000:
        audio, sr = sf.read(str(wav_path), dtype="float32")
        dur = len(audio) / float(sr)
        if 1.0 <= dur <= 11.5:
            return {
                "audio": f"training/external_data/quran_tartil/{fname}",
                "text": text,
                "dhikr_key": "quran_arabic",
                "category": "quran_tartil",
                "duration_sec": round(dur, 3),
                "source_file": f"everyayah:{tag}",
                "is_augmented": False,
            }
        return None

    url = f"https://everyayah.com/data/{reciter_dir}/{surah:03d}{ayah:03d}.mp3"
    try:
        req = urllib.request.Request(url, headers={"User-Agent": "TasbeehPlus/3.0"})
        with urllib.request.urlopen(req, timeout=20) as r:
            raw = r.read()
        proc = subprocess.run(
            [
                "ffmpeg", "-y", "-hide_banner", "-loglevel", "error",
                "-i", "pipe:0", "-ar", "16000", "-ac", "1", "-f", "s16le", "pipe:1",
            ],
            input=raw,
            capture_output=True,
            check=True,
        )
        samples = np.frombuffer(proc.stdout, dtype=np.int16).astype(np.float32) / 32768.0
        dur = len(samples) / 16000.0
        if dur < 1.0 or dur > 11.5:
            return None
        sf.write(str(wav_path), samples, 16000, subtype="PCM_16")
        return {
            "audio": f"training/external_data/quran_tartil/{fname}",
            "text": text,
            "dhikr_key": "quran_arabic",
            "category": "quran_tartil",
            "duration_sec": round(dur, 3),
            "source_file": f"everyayah:{tag}",
            "is_augmented": False,
        }
    except Exception:
        return None


def main() -> None:
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    all_ayahs = []
    for s in SURAHS:
        try:
            all_ayahs.extend(fetch_surah_ayahs(s))
        except Exception as exc:
            print(f"[WARN] Surah {s}: {exc}")

    print(f"Loaded {len(all_ayahs)} clean Quranic ayah texts across {len(SURAHS)} surahs.")
    jobs = []
    for i, (s, a, txt) in enumerate(all_ayahs):
        r_dir, tag = RECITERS[i % len(RECITERS)]
        jobs.append((r_dir, tag, s, a, txt))
        if len(jobs) >= TARGET_COUNT + 60:
            break

    records = []
    with ThreadPoolExecutor(max_workers=8) as pool:
        futs = [pool.submit(download_ayah, *j) for j in jobs]
        for fut in as_completed(futs):
            rec = fut.result()
            if rec:
                records.append(rec)
            if len(records) >= TARGET_COUNT:
                break

    with open(MANIFEST_PATH, "w", encoding="utf-8") as f:
        for r in records:
            f.write(json.dumps(r, ensure_ascii=False) + "\n")
    print(f"[OK] Saved {len(records)} multi-reciter Quranic clips -> {MANIFEST_PATH}")


if __name__ == "__main__":
    main()
