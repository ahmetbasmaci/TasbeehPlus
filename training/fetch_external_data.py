"""
TasbeehPlus - External Arabic Speech & Multi-Voice Dhikr Dataset Builder
1. Fetches real everyday Arabic speech (MASC-Arabic, SADA22, Common Voice 18) via Hugging Face Datasets Server.
2. Mines real human recordings containing Dhikr phrases (أستغفر الله، لا إله إلا الله، سبحان الله، ...) from HF datasets.
3. Synthesizes multi-dialect Arabic Neural TTS Dhikr variations (14+ Arabic voices including Syrian/Levantine/Gulf/Egyptian)
   so all 6 default Dhikrs + aliases + fast repetitions are strongly represented.
Outputs 16kHz mono PCM16 WAV files and training/external_data/external_manifest.jsonl.
"""

from __future__ import annotations

import asyncio
import hashlib
import json
import random
import re
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path
from typing import Any

import edge_tts
import numpy as np
import soundfile as sf


PROJECT_ROOT = Path(__file__).resolve().parent.parent
CONFIG_PATH = PROJECT_ROOT / "training" / "config.json"


def load_config() -> dict[str, Any]:
    with open(CONFIG_PATH, "r", encoding="utf-8") as f:
        return json.load(f)


def normalize_ar_for_check(text: str) -> str:
    text = re.sub(r"[\u064B-\u065F\u0670\u0640]", "", text)
    text = re.sub(r"[إأآا]", "ا", text)
    text = text.replace("ى", "ي").replace("ة", "ه")
    text = re.sub(r"[^\u0621-\u064A\s]", " ", text)
    return re.sub(r"\s+", " ", text).strip()


def clean_transcript(text: str) -> str:
    text = text.replace("،", " ").replace(",", " ")
    text = re.sub(r"\s+", " ", text).strip()
    return text


def http_get_json(url: str, timeout: int = 20, retries: int = 3) -> dict[str, Any]:
    last_err: Exception | None = None
    for attempt in range(retries):
        try:
            req = urllib.request.Request(url, headers={"User-Agent": "TasbeehPlus-DatasetBuilder/1.0"})
            with urllib.request.urlopen(req, timeout=timeout) as resp:
                return json.loads(resp.read().decode("utf-8"))
        except Exception as exc:
            last_err = exc
            time.sleep(1.5 * (attempt + 1))
    raise RuntimeError(f"GET JSON failed for {url}: {last_err}")


def download_and_convert_to_wav(url: str, dst_wav: Path, sample_rate: int = 16000) -> float | None:
    """Download audio from URL, convert to 16kHz mono PCM16 WAV via ffmpeg, return duration_sec or None."""
    if dst_wav.exists() and dst_wav.stat().st_size > 1000:
        try:
            info = sf.info(str(dst_wav))
            return float(info.duration)
        except Exception:
            dst_wav.unlink(missing_ok=True)

    dst_wav.parent.mkdir(parents=True, exist_ok=True)
    tmp_raw: Path | None = None
    try:
        req = urllib.request.Request(url, headers={"User-Agent": "TasbeehPlus-DatasetBuilder/1.0"})
        with urllib.request.urlopen(req, timeout=25) as resp:
            raw_bytes = resp.read()
        if len(raw_bytes) < 512:
            return None

        suffix = ".mp3" if ".mp3" in url.lower() else ".wav"
        with tempfile.NamedTemporaryFile(delete=False, suffix=suffix) as tf:
            tf.write(raw_bytes)
            tmp_raw = Path(tf.name)

        cmd = [
            "ffmpeg",
            "-y",
            "-loglevel",
            "error",
            "-i",
            str(tmp_raw),
            "-ac",
            "1",
            "-ar",
            str(sample_rate),
            "-sample_fmt",
            "s16",
            str(dst_wav),
        ]
        proc = subprocess.run(cmd, capture_output=True, text=True)
        if proc.returncode != 0 or not dst_wav.exists():
            dst_wav.unlink(missing_ok=True)
            return None

        info = sf.info(str(dst_wav))
        return float(info.duration)
    except Exception:
        dst_wav.unlink(missing_ok=True)
        return None
    finally:
        if tmp_raw is not None:
            tmp_raw.unlink(missing_ok=True)


def convert_file_to_wav(src_file: Path, dst_wav: Path, sample_rate: int = 16000) -> float | None:
    dst_wav.parent.mkdir(parents=True, exist_ok=True)
    cmd = [
        "ffmpeg",
        "-y",
        "-loglevel",
        "error",
        "-i",
        str(src_file),
        "-ac",
        "1",
        "-ar",
        str(sample_rate),
        "-sample_fmt",
        "s16",
        str(dst_wav),
    ]
    proc = subprocess.run(cmd, capture_output=True, text=True)
    if proc.returncode != 0 or not dst_wav.exists():
        dst_wav.unlink(missing_ok=True)
        return None
    try:
        return float(sf.info(str(dst_wav)).duration)
    except Exception:
        dst_wav.unlink(missing_ok=True)
        return None


def extract_audio_url(row: dict[str, Any]) -> str | None:
    audio_field = row.get("audio")
    if isinstance(audio_field, list) and audio_field:
        first = audio_field[0]
        if isinstance(first, dict) and first.get("src"):
            return str(first["src"])
    elif isinstance(audio_field, dict) and audio_field.get("src"):
        return str(audio_field["src"])
    return None


def fetch_general_arabic(cfg: dict[str, Any], ext_dir: Path, sr: int) -> list[dict[str, Any]]:
    ecfg = cfg["external_data"]
    base_url = ecfg["datasets_server_base_url"].rstrip("/")
    min_dur = float(ecfg["min_duration_sec"])
    max_dur = float(ecfg["max_duration_sec"])
    workers = int(ecfg.get("download_workers", 8))

    out_dir = ext_dir / "general_arabic"
    out_dir.mkdir(parents=True, exist_ok=True)

    records: list[dict[str, Any]] = []
    for src in ecfg["general_arabic_sources"]:
        name = src["name"]
        dataset = src["dataset"]
        config_name = src.get("config", "default")
        split = src.get("split", "train")
        text_col = src["text_column"]
        target = int(src["target_count"])
        offsets = [int(x) for x in src["page_offsets"]]

        print(f"[GENERAL] Fetching up to {target} clips from {dataset}...", flush=True)
        candidates: list[tuple[int, str, str]] = []  # (row_idx, audio_url, text)
        seen_texts: set[str] = set()

        for offset in offsets:
            if len(candidates) >= int(target * 1.35):
                break
            url = (
                f"{base_url}/rows?dataset={urllib.parse.quote(dataset)}"
                f"&config={urllib.parse.quote(config_name)}"
                f"&split={urllib.parse.quote(split)}&offset={offset}&length=100"
            )
            try:
                data = http_get_json(url, timeout=20)
            except Exception as exc:
                print(f"  [WARN] Failed page offset={offset} for {dataset}: {exc}", flush=True)
                continue

            for item in data.get("rows", []):
                row_idx = int(item.get("row_idx", offset))
                row = item.get("row", {})
                raw_text = str(row.get(text_col) or row.get("text") or "").strip()
                text = clean_transcript(raw_text)
                if len(text) < 4 or len(text) > 220:
                    continue
                # Must contain Arabic characters
                if not re.search(r"[\u0621-\u064A]{2,}", text):
                    continue
                norm = normalize_ar_for_check(text)
                if norm in seen_texts:
                    continue
                audio_url = extract_audio_url(row)
                if not audio_url:
                    continue
                seen_texts.add(norm)
                candidates.append((row_idx, audio_url, text))

        collected = 0
        with ThreadPoolExecutor(max_workers=workers) as pool:
            futures = {}
            for row_idx, audio_url, text in candidates:
                wav_path = out_dir / f"{name}_{row_idx:06d}.wav"
                fut = pool.submit(download_and_convert_to_wav, audio_url, wav_path, sr)
                futures[fut] = (wav_path, text, name)

            for fut in as_completed(futures):
                wav_path, text, src_name = futures[fut]
                dur = fut.result()
                if dur is None or dur < min_dur or dur > max_dur:
                    wav_path.unlink(missing_ok=True)
                    continue
                records.append(
                    {
                        "audio": str(wav_path.relative_to(PROJECT_ROOT)).replace("\\", "/"),
                        "text": text,
                        "dhikr_key": "general_arabic",
                        "category": "general_arabic",
                        "split_hint": "train",
                        "duration_sec": round(dur, 3),
                        "source_file": f"hf:{dataset}",
                    }
                )
                collected += 1
                if collected >= target:
                    for pending_fut in futures:
                        pending_fut.cancel()
                    break

        print(f"  [OK] {dataset}: collected {collected} clips", flush=True)

    return records


def mine_real_dhikr_clips(cfg: dict[str, Any], ext_dir: Path, sr: int) -> list[dict[str, Any]]:
    ecfg = cfg["external_data"]
    base_url = ecfg["datasets_server_base_url"].rstrip("/")
    min_dur = float(ecfg["min_duration_sec"])
    max_dur = float(ecfg["max_duration_sec"])
    workers = int(ecfg.get("download_workers", 8))

    out_dir = ext_dir / "mined_dhikr"
    out_dir.mkdir(parents=True, exist_ok=True)

    records: list[dict[str, Any]] = []
    seen_keys: set[str] = set()

    for src in ecfg.get("dhikr_mining_sources", []):
        name = src["name"]
        dataset = src["dataset"]
        config_name = src.get("config", "default")
        split = src.get("split", "train")
        text_col = src["text_column"]

        for qobj in ecfg.get("dhikr_mining_queries", []):
            dhikr_key = qobj["dhikr_key"]
            query = qobj["query"]
            max_items = int(qobj.get("max_per_source", 25))

            url = (
                f"{base_url}/search?dataset={urllib.parse.quote(dataset)}"
                f"&config={urllib.parse.quote(config_name)}"
                f"&split={urllib.parse.quote(split)}"
                f"&query={urllib.parse.quote(query)}&offset=0&length={min(100, max_items * 2)}"
            )
            try:
                data = http_get_json(url, timeout=15, retries=2)
            except Exception as exc:
                print(f"  [SKIP] Search unavailable for {dataset} ({query}): {exc}", flush=True)
                continue

            rows = data.get("rows", [])
            if not rows:
                continue

            tasks: list[tuple[Path, str, str]] = []
            for item in rows:
                row_idx = int(item.get("row_idx", 0))
                row = item.get("row", {})
                raw_text = str(row.get(text_col) or row.get("text") or "").strip()
                text = clean_transcript(raw_text)
                if len(text) < 4 or len(text) > 180:
                    continue
                audio_url = extract_audio_url(row)
                if not audio_url:
                    continue
                uid = f"{name}_{row_idx}"
                if uid in seen_keys:
                    continue
                seen_keys.add(uid)
                wav_path = out_dir / f"{dhikr_key}_{name}_{row_idx:06d}.wav"
                tasks.append((wav_path, audio_url, text))

            collected = 0
            with ThreadPoolExecutor(max_workers=workers) as pool:
                futs = {
                    pool.submit(download_and_convert_to_wav, aurl, wp, sr): (wp, txt)
                    for wp, aurl, txt in tasks
                }
                for fut in as_completed(futs):
                    wp, txt = futs[fut]
                    dur = fut.result()
                    if dur is None or dur < min_dur or dur > max_dur:
                        wp.unlink(missing_ok=True)
                        continue
                    records.append(
                        {
                            "audio": str(wp.relative_to(PROJECT_ROOT)).replace("\\", "/"),
                            "text": txt,
                            "dhikr_key": dhikr_key,
                            "category": "mined_dhikr",
                            "split_hint": "train",
                            "duration_sec": round(dur, 3),
                            "source_file": f"hf_search:{dataset}",
                        }
                    )
                    collected += 1
                    if collected >= max_items:
                        for pf in futs:
                            pf.cancel()
                        break

            print(f"  [MINED] {dataset} | {dhikr_key} ('{query}'): {collected} real human clips", flush=True)

    return records


async def _synth_one(
    sem: asyncio.Semaphore,
    phrase_tts: str,
    label_text: str,
    voice: str,
    rate: str,
    dhikr_key: str,
    split_hint: str,
    dst_wav: Path,
    sr: int,
) -> dict[str, Any] | None:
    if dst_wav.exists() and dst_wav.stat().st_size > 1000:
        try:
            dur = float(sf.info(str(dst_wav)).duration)
            return {
                "audio": str(dst_wav.relative_to(PROJECT_ROOT)).replace("\\", "/"),
                "text": label_text,
                "dhikr_key": dhikr_key,
                "category": "tts_dhikr",
                "split_hint": split_hint,
                "duration_sec": round(dur, 3),
                "source_file": f"edge_tts:{voice}:{rate}",
            }
        except Exception:
            dst_wav.unlink(missing_ok=True)

    async with sem:
        tmp_mp3: Path | None = None
        for attempt in range(3):
            try:
                with tempfile.NamedTemporaryFile(delete=False, suffix=".mp3") as tf:
                    tmp_mp3 = Path(tf.name)
                comm = edge_tts.Communicate(phrase_tts, voice=voice, rate=rate)
                await comm.save(str(tmp_mp3))
                dur = convert_file_to_wav(tmp_mp3, dst_wav, sample_rate=sr)
                if dur is not None and 0.4 <= dur <= 12.0:
                    return {
                        "audio": str(dst_wav.relative_to(PROJECT_ROOT)).replace("\\", "/"),
                        "text": label_text,
                        "dhikr_key": dhikr_key,
                        "category": "tts_dhikr",
                        "split_hint": split_hint,
                        "duration_sec": round(dur, 3),
                        "source_file": f"edge_tts:{voice}:{rate}",
                    }
            except Exception:
                await asyncio.sleep(1.0 * (attempt + 1))
            finally:
                if tmp_mp3 is not None:
                    tmp_mp3.unlink(missing_ok=True)
                    tmp_mp3 = None
    return None


async def synthesize_dhikr_tts(cfg: dict[str, Any], ext_dir: Path, sr: int) -> list[dict[str, Any]]:
    ecfg = cfg["external_data"]
    train_voices: list[str] = ecfg["tts_voices"]
    val_voices: list[str] = ecfg["tts_val_voices"]
    rates: list[str] = ecfg["tts_rates"]
    phrases_map: dict[str, list[str]] = ecfg["tts_dhikr_phrases"]

    out_dir = ext_dir / "tts_dhikr"
    out_dir.mkdir(parents=True, exist_ok=True)

    rng = random.Random(int(cfg["training"]["seed"]))
    sem = asyncio.Semaphore(6)
    coros = []

    for dhikr_key, phrases in phrases_map.items():
        # Heavier coverage for astaghfirullah & la_ilaha_illa_allah (not in user's raw recordings)
        is_priority = dhikr_key in {"astaghfirullah", "la_ilaha_illa_allah"}
        voices_per_phrase = 10 if is_priority else 5

        for p_idx, phrase_tts in enumerate(phrases):
            label_text = clean_transcript(phrase_tts)
            chosen_voices = rng.sample(train_voices, k=min(voices_per_phrase, len(train_voices)))
            for v in chosen_voices:
                rate = rng.choice(rates)
                # For priority dhikrs, add a second faster/slower rate for extra robustness
                rate_list = [rate]
                if is_priority and p_idx < 3:
                    other_rates = [r for r in rates if r != rate]
                    if other_rates:
                        rate_list.append(rng.choice(other_rates))
                for r in rate_list:
                    slug = hashlib.md5(f"{dhikr_key}|{phrase_tts}|{v}|{r}".encode("utf-8")).hexdigest()[:10]
                    dst = out_dir / f"{dhikr_key}_train_{slug}.wav"
                    coros.append(_synth_one(sem, phrase_tts, label_text, v, r, dhikr_key, "train", dst, sr))

            # Held-out validation voices (never seen in training!)
            for v in val_voices:
                if p_idx < 2:
                    slug = hashlib.md5(f"val|{dhikr_key}|{phrase_tts}|{v}".encode("utf-8")).hexdigest()[:10]
                    dst = out_dir / f"{dhikr_key}_val_{slug}.wav"
                    coros.append(_synth_one(sem, phrase_tts, label_text, v, "+0%", dhikr_key, "val", dst, sr))

    print(f"[TTS] Synthesizing {len(coros)} multi-voice Arabic Dhikr clips across {len(train_voices) + len(val_voices)} voices...", flush=True)
    results = await asyncio.gather(*coros)
    records = [r for r in results if r is not None]
    print(f"[TTS] Generated {len(records)} clean 16kHz Dhikr clips!", flush=True)
    return records


def main() -> None:
    cfg = load_config()
    sr = int(cfg["audio"]["sample_rate"])
    ext_dir = PROJECT_ROOT / cfg["paths"]["external_data_dir"]
    ext_dir.mkdir(parents=True, exist_ok=True)

    general_records = fetch_general_arabic(cfg, ext_dir, sr)
    mined_records = mine_real_dhikr_clips(cfg, ext_dir, sr)
    tts_records = asyncio.run(synthesize_dhikr_tts(cfg, ext_dir, sr))

    all_external = general_records + mined_records + tts_records
    manifest_path = ext_dir / "external_manifest.jsonl"
    with open(manifest_path, "w", encoding="utf-8") as f:
        for rec in all_external:
            f.write(json.dumps(rec, ensure_ascii=False) + "\n")

    print(
        f"[DONE] External dataset ready -> {manifest_path}\n"
        f"       General Arabic : {len(general_records)}\n"
        f"       Mined Real Dhikr: {len(mined_records)}\n"
        f"       Multi-Voice TTS : {len(tts_records)}\n"
        f"       Total External  : {len(all_external)}",
        flush=True,
    )


if __name__ == "__main__":
    main()
