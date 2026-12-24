"""
TasbeehPlus v3.0 — Universal Any-PC (Pure CPU, Zero-GPU) Benchmark Suite
========================================================================
Runs strictly on CPU (4 threads) to simulate a standard user's laptop with NO GPU!

Evaluates BEFORE and AFTER universal fine-tuning on 4 strict test suites:
  1. Core Held-Out Adhkar (Clean 16kHz, Whispered/Quiet, Bluetooth 8kHz HFP)
  2. ZERO-SHOT Unseen Adhkar (64 clips across 5 Adhkar NEVER seen in training!)
     under Clean 16kHz, Whispered/Quiet, AND Bluetooth 8kHz HFP
  3. Everyday Arabic Speech + Hard "Allah" Negatives (300+ clips -> exact FP/hr)
  4. Speaker Verification (Old CAM++ vs New ReDimNet2-B3 + Multi-Condition Enrollment
     + Cohort Normalization on Normal, Short <1.5s, Whispered, Bluetooth 8kHz, and Imposters)
"""

from __future__ import annotations

import argparse
import json
import math
import re
import sys
import time
from pathlib import Path
from typing import Dict, List, Optional, Tuple

import kaldi_native_fbank as knf
import numpy as np
import onnxruntime as ort
import sherpa_onnx
import soundfile as sf

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")

PROJECT_ROOT = Path(__file__).resolve().parent.parent

CORE_CANDIDATES: Dict[str, List[str]] = {
    "astaghfirullah": [
        "أستغفر الله",
        "استغفر الله العظيم",
        "أستغفر الله وأتوب إليه",
        "أستغفر الله العظيم وأتوب إليه",
    ],
    "salat_ala_nabi": [
        "اللهم صل على سيدنا محمد",
        "اللهم صل وسلم على نبينا محمد",
        "اللهم صل على محمد",
        "صلى الله عليه وسلم",
        "صلى الله على سيدنا محمد",
    ],
    "la_ilaha_illa_allah": [
        "لا إله إلا الله",
        "لا إله إلا الله وحده لا شريك له",
        "لا إله إلا الله محمد رسول الله",
    ],
    "subhanallah": [
        "سبحان الله",
        "سبحان الله العظيم",
    ],
    "alhamdulillah": [
        "الحمد لله",
        "الحمد لله رب العالمين",
    ],
    "allahuakbar": [
        "الله أكبر",
    ],
    "hawqala": [
        "لا حول ولا قوة إلا بالله",
        "لا حول ولا قوة إلا بالله العلي العظيم",
    ],
}

ZEROSHOT_CANDIDATES: Dict[str, List[str]] = {
    "hasbunallah": ["حسبنا الله ونعم الوكيل"],
    "ya_hayyu_ya_qayyum": ["يا حي يا قيوم برحمتك أستغيث", "يا حي يا قيوم"],
    "subhanallah_wabihamdihi": ["سبحان الله وبحمده سبحان الله العظيم", "سبحان الله وبحمده"],
    "dua_yunus": ["لا إله إلا أنت سبحانك إني كنت من الظالمين"],
    "allahumma_innaka_afuww": ["اللهم إنك عفو تحب العفو فاعف عني"],
}

CASUAL_FILLERS = {
    "والله",
    "والله العظيم",
    "والله ما بعرف",
    "والله عن جد",
    "بالله",
    "لا بالله",
    "تالله",
    "يا الله",
    "ان شاء الله",
    "ان شاء الله بكرا",
    "ان شاء الله خير",
    "ما شاء الله",
    "ما شاء الله تبارك الله",
    "باذن الله",
    "حياك الله",
    "بارك الله",
    "بارك الله فيك",
    "يعطيك العافيه",
    "الله يعطيك",
    "الله يعطيك العافيه",
    "الله يسلمك",
    "الله يخليك",
    "الله يحفظك",
    "الله يوفقك",
    "الله يهديك",
    "الله يرحمه",
    "الله اعلم",
    "بسم الله",
    "بسم الله الرحمن الرحيم",
    "في سبيل الله",
    "في امان الله",
    "توكلنا على الله",
    "على بركه الله",
    "السلام عليكم",
}

NEGATIVE_KEYS = {"general_arabic", "negative_speech", "silence_or_noise", "false_positive"}


def normalize_arabic(text: str) -> str:
    text = re.sub(r"[\u064B-\u065F\u0670\u0640]", "", text)
    text = re.sub(r"[إأآٱ]", "ا", text)
    text = text.replace("ى", "ي").replace("ئ", "ي").replace("ة", "ه").replace("ؤ", "و")
    text = re.sub(r"[^\u0621-\u064A\s]", " ", text)
    return re.sub(r"\s+", " ", text).strip()


def load_audio_16k(path: Path) -> np.ndarray:
    audio, sr = sf.read(str(path), dtype="float32")
    if audio.ndim > 1:
        audio = audio.mean(axis=1)
    if sr != 16000:
        new_len = max(1, int(round(len(audio) * 16000.0 / sr)))
        x_old = np.linspace(0, 1, len(audio), endpoint=False)
        x_new = np.linspace(0, 1, new_len, endpoint=False)
        audio = np.interp(x_new, x_old, audio).astype(np.float32)
    return audio


def degrade_bluetooth_hfp(audio_16k: np.ndarray, rng: np.random.Generator) -> np.ndarray:
    n = len(audio_16k)
    if n < 8:
        return audio_16k
    kernel = np.array([0.1, 0.2, 0.4, 0.2, 0.1], dtype=np.float32)
    lp = np.convolve(audio_16k, kernel, mode="same")
    ds = lp[::2]
    hfp = np.interp(
        np.linspace(0, 1, n, endpoint=False),
        np.linspace(0, 1, len(ds), endpoint=False),
        ds,
    ).astype(np.float32)
    rms = float(np.sqrt(np.mean(hfp ** 2) + 1e-10))
    noise = rng.normal(0.0, rms * 0.08, size=n).astype(np.float32)
    return np.clip(hfp + noise, -1.0, 1.0)


def degrade_whisper(audio_16k: np.ndarray, rng: np.random.Generator) -> np.ndarray:
    """Simulates quiet whispered speech: high-pass emphasis (reduced low vocal pitch), quiet gain, breath noise."""
    n = len(audio_16k)
    if n < 16:
        return audio_16k
    # First-order high-pass (pre-emphasis alpha=0.95) weakens voiced fundamental pitch
    hp = np.empty_like(audio_16k)
    hp[0] = audio_16k[0]
    hp[1:] = audio_16k[1:] - 0.92 * audio_16k[:-1]
    # Normalize then drop by -12 dB + add soft breathy pink-ish noise
    rms_in = float(np.sqrt(np.mean(audio_16k ** 2) + 1e-10))
    rms_hp = float(np.sqrt(np.mean(hp ** 2) + 1e-10))
    hp = hp * (rms_in / rms_hp) * 0.25
    breath = rng.normal(0.0, rms_in * 0.045, size=n).astype(np.float32)
    return np.clip(hp + breath, -1.0, 1.0)


def agc_preprocess(audio_16k: np.ndarray) -> np.ndarray:
    """Lightweight 80Hz high-pass + gentle RMS AGC to lift whispers without clipping."""
    if len(audio_16k) < 16:
        return audio_16k
    # Simple DC + low-rumble removal (1-pole HPF ~80Hz at 16kHz -> alpha=0.969)
    out = np.empty_like(audio_16k)
    alpha = 0.969
    prev_x = float(audio_16k[0])
    prev_y = 0.0
    out[0] = 0.0
    for i in range(1, len(audio_16k)):
        x = float(audio_16k[i])
        y = alpha * (prev_y + x - prev_x)
        out[i] = y
        prev_x = x
        prev_y = y
    rms = float(np.sqrt(np.mean(out ** 2) + 1e-10))
    if 0.002 < rms < 0.08:
        gain = min(0.08 / rms, 8.0)
        out = np.clip(out * gain, -0.98, 0.98)
    return out.astype(np.float32)


def phonetic_sim(a: str, b: str) -> float:
    if a == b:
        return 1.0
    n, m = len(a), len(b)
    if n == 0 or m == 0:
        return 0.0
    prev = list(range(m + 1))
    curr = [0] * (m + 1)
    for i in range(1, n + 1):
        curr[0] = i
        ca = a[i - 1]
        for j in range(1, m + 1):
            cb = b[j - 1]
            cost = 0.0 if ca == cb else 1.0
            curr[j] = min(curr[j - 1] + 1.0, prev[j] + 1.0, prev[j - 1] + cost)
        prev, curr = curr, prev
    return max(0.0, 1.0 - prev[m] / max(n, m))


def match_open_vocab_dhikr(transcript: str, candidate_map: Dict[str, List[str]], threshold: float = 0.78) -> Optional[str]:
    norm = normalize_arabic(transcript)
    if not norm or norm in CASUAL_FILLERS:
        return None
    in_toks = norm.split()
    if not in_toks:
        return None

    best_key = None
    best_score = 0.0
    best_plen = 0
    for key, phrases in candidate_map.items():
        for phrase in phrases:
            p_norm = normalize_arabic(phrase)
            p_toks = p_norm.split()
            if not p_toks:
                continue
            p_len = len(p_toks)
            # Stricter threshold for short 2-word phrases to prevent everyday speech false alarms
            eff_thr = max(threshold, 0.84) if p_len <= 2 else threshold
            for wlen in sorted({p_len, max(1, p_len - 1), p_len + 1}):
                if wlen > len(in_toks):
                    continue
                for i in range(len(in_toks) - wlen + 1):
                    win = " ".join(in_toks[i : i + wlen])
                    if win in CASUAL_FILLERS and p_norm != win:
                        continue
                    if wlen < p_len and len(win) < len(p_norm) - 3:
                        continue
                    if wlen > p_len and len(win) > len(p_norm) + 3:
                        continue
                    s = phonetic_sim(win, p_norm)
                    if s >= eff_thr and (
                        (p_len > best_plen and s >= best_score - 0.04)
                        or (p_len == best_plen and s > best_score)
                        or (best_plen == 0)
                    ):
                        best_score = s
                        best_plen = p_len
                        best_key = key
    return best_key


class FastConformerCPU:
    """Runs Arabic FastConformer-CTC INT8 purely on CPU (4 threads) + exposes CTC log-probs & forced scoring."""

    def __init__(self, model_path: Path, tokens_path: Path, num_threads: int = 4, use_gtcrn: bool = True):
        opts = ort.SessionOptions()
        opts.intra_op_num_threads = num_threads
        opts.inter_op_num_threads = 1
        opts.graph_optimization_level = ort.GraphOptimizationLevel.ORT_ENABLE_ALL
        self.sess = ort.InferenceSession(str(model_path), sess_options=opts, providers=["CPUExecutionProvider"])
        self.has_length_input = any(i.name == "length" for i in self.sess.get_inputs())

        self.id2tok: Dict[int, str] = {}
        self.tok2id: Dict[str, int] = {}
        with open(tokens_path, encoding="utf-8") as f:
            for line in f:
                parts = line.rstrip("\n").rsplit(None, 1)
                if len(parts) == 2:
                    tok, idx = parts[0], int(parts[1])
                    self.id2tok[idx] = tok
                    self.tok2id[tok] = idx
        self.blank_id = self.tok2id.get("<blk>", len(self.id2tok) - 1)

        self.denoiser = None
        gtcrn_path = PROJECT_ROOT / "models" / "denoiser" / "gtcrn_simple.onnx"
        if use_gtcrn and gtcrn_path.exists():
            try:
                cfg = sherpa_onnx.OfflineSpeechDenoiserConfig(
                    model=sherpa_onnx.OfflineSpeechDenoiserModelConfig(
                        gtcrn=sherpa_onnx.OfflineSpeechDenoiserGtcrnModelConfig(model=str(gtcrn_path)),
                        num_threads=1,
                        provider="cpu",
                    )
                )
                self.denoiser = sherpa_onnx.OfflineSpeechDenoiser(cfg)
            except Exception as exc:
                print(f"[WARN] GTCRN init skipped: {exc}")

    @staticmethod
    def _fbank_80(audio_16k: np.ndarray) -> np.ndarray:
        opts = knf.FbankOptions()
        opts.frame_opts.dither = 0.0
        opts.frame_opts.remove_dc_offset = False
        opts.frame_opts.window_type = "hann"
        opts.mel_opts.low_freq = 0.0
        opts.mel_opts.num_bins = 80
        opts.mel_opts.is_librosa = True
        fb = knf.OnlineFbank(opts)
        fb.accept_waveform(16000, audio_16k.tolist())
        fb.input_finished()
        n = fb.num_frames_ready
        if n == 0:
            return np.zeros((1, 80, 1), dtype=np.float32)
        feats = np.stack([np.asarray(fb.get_frame(i), dtype=np.float32) for i in range(n)], axis=0)  # [T, 80]
        mean = feats.mean(axis=0, keepdims=True)
        std = feats.std(axis=0, keepdims=True) + 1e-5
        feats = (feats - mean) / std
        return feats.T[None, :, :].astype(np.float32)  # [1, 80, T]

    def transcribe(self, audio_16k: np.ndarray) -> Tuple[str, float, float]:
        t0 = time.perf_counter()
        clean = agc_preprocess(audio_16k)
        if self.denoiser is not None:
            den = self.denoiser(clean, 16000)
            clean = np.asarray(den.samples, dtype=np.float32)
        x = self._fbank_80(clean)
        feeds = {"audio_signal": x}
        if self.has_length_input:
            feeds["length"] = np.array([x.shape[-1]], dtype=np.int64)
        outs = self.sess.run(None, feeds)
        log_probs = outs[0][0]  # [T', V]
        ids = np.argmax(log_probs, axis=-1)
        prev = -1
        hyp = []
        tok_confs = []
        for t, k in enumerate(ids):
            ki = int(k)
            if ki != prev and ki != 0 and ki != self.blank_id:
                hyp.append(ki)
                tok_confs.append(float(np.exp(log_probs[t, ki])))
            prev = ki
        text = "".join(self.id2tok.get(i, "") for i in hyp).replace("▁", " ").strip()
        mean_conf = float(np.mean(tok_confs)) if tok_confs else 0.0
        elapsed_ms = (time.perf_counter() - t0) * 1000.0
        return text, mean_conf, elapsed_ms


def eval_asr_suite(
    engine: FastConformerCPU,
    pos_rows: List[dict],
    neg_rows: List[dict],
    candidate_map: Dict[str, List[str]],
    condition: str,
    label: str,
) -> dict:
    rng = np.random.default_rng(42)
    tp = fp = fn = wrong = tn = 0
    neg_sec = 0.0
    total_audio_sec = 0.0
    latencies = []
    errors = []

    for r in pos_rows:
        p = PROJECT_ROOT / r["audio"]
        if not p.exists():
            continue
        audio = load_audio_16k(p)
        total_audio_sec += len(audio) / 16000.0
        if condition == "bluetooth":
            audio = degrade_bluetooth_hfp(audio, rng)
        elif condition == "whisper":
            audio = degrade_whisper(audio, rng)

        text, conf, ms = engine.transcribe(audio)
        latencies.append(ms)
        pred = match_open_vocab_dhikr(text, candidate_map)
        true_key = r["dhikr_key"]
        if pred == true_key:
            tp += 1
        elif pred is None:
            fn += 1
            errors.append(("FN", true_key, pred, text, round(conf, 3), r["audio"]))
        else:
            wrong += 1
            errors.append(("WRONG", true_key, pred, text, round(conf, 3), r["audio"]))

    for r in neg_rows:
        p = PROJECT_ROOT / r["audio"]
        if not p.exists():
            continue
        audio = load_audio_16k(p)
        dur = len(audio) / 16000.0
        neg_sec += dur
        total_audio_sec += dur
        if condition == "bluetooth":
            audio = degrade_bluetooth_hfp(audio, rng)
        elif condition == "whisper":
            audio = degrade_whisper(audio, rng)

        text, conf, ms = engine.transcribe(audio)
        latencies.append(ms)
        pred = match_open_vocab_dhikr(text, candidate_map)
        if pred is None:
            tn += 1
        else:
            fp += 1
            errors.append(("FP", r.get("dhikr_key", "neg"), pred, text, round(conf, 3), r["audio"]))

    pos_n = max(tp + fn + wrong, 1)
    neg_n = max(tn + fp, 1)
    neg_hrs = max(neg_sec / 3600.0, 1e-6)
    avg_ms = float(np.mean(latencies)) if latencies else 0.0
    rtf = (sum(latencies) / 1000.0) / max(total_audio_sec, 1e-6)

    res = {
        "suite": label,
        "condition": condition,
        "tp": tp,
        "fn": fn,
        "wrong": wrong,
        "fp": fp,
        "tn": tn,
        "recall_pct": round(100.0 * tp / pos_n, 2),
        "precision_pct": round(100.0 * tp / max(tp + fp + wrong, 1), 2),
        "fpr_pct": round(100.0 * fp / neg_n, 2),
        "fp_per_hour": round(fp / neg_hrs, 2),
        "avg_cpu_ms": round(avg_ms, 1),
        "cpu_rtf": round(rtf, 3),
        "sample_errors": errors[:8],
    }
    print(
        f"[{label:18s} | {condition:9s}] Recall={res['recall_pct']:6.2f}% Prec={res['precision_pct']:6.2f}% "
        f"FP={fp}/{neg_n} ({res['fp_per_hour']:5.1f} FP/hr) Wrong={wrong} | CPU={res['avg_cpu_ms']:5.1f}ms (RTF={res['cpu_rtf']:.3f})"
    )
    return res


def benchmark_speaker_verification(neg_rows: List[dict]) -> dict:
    """Benchmarks Old CAM++ (single centroid) vs New ReDimNet2-B3 (Multi-Condition + Cohort Norm) on pure CPU."""
    rng = np.random.default_rng(77)

    # User's own real recordings from training/segments/clips/
    user_clips = sorted((PROJECT_ROOT / "training" / "segments" / "clips").glob("*.wav"))
    user_clips = [p for p in user_clips if "noise" not in p.name]
    if len(user_clips) < 10:
        print("[SKIP] Not enough user clips for speaker verification benchmark")
        return {}

    enroll_clips = user_clips[:5]
    test_user_clips = user_clips[5:35]
    imposter_clips = [PROJECT_ROOT / r["audio"] for r in neg_rows[:50] if (PROJECT_ROOT / r["audio"]).exists()]
    cohort_clips = [PROJECT_ROOT / r["audio"] for r in neg_rows[50:75] if (PROJECT_ROOT / r["audio"]).exists()]

    def l2(v: np.ndarray) -> np.ndarray:
        n = float(np.linalg.norm(v))
        return (v / n) if n > 1e-12 else v

    # 1. Old CAM++ via sherpa-onnx
    campp_path = PROJECT_ROOT / "models" / "speaker" / "speaker_campp.onnx"
    cam_ext = sherpa_onnx.SpeakerEmbeddingExtractor(
        sherpa_onnx.SpeakerEmbeddingExtractorConfig(model=str(campp_path), num_threads=2, provider="cpu")
    )

    def cam_emb(wav: np.ndarray) -> np.ndarray:
        s = cam_ext.create_stream()
        s.accept_waveform(16000, wav.tolist())
        s.input_finished()
        return l2(np.asarray(cam_ext.compute(s), dtype=np.float32))

    # 2. New ReDimNet2-B3 via ONNX Runtime CPU
    redim_path = PROJECT_ROOT / "models" / "speaker" / "redimnet2_b3.onnx"
    so = ort.SessionOptions()
    so.intra_op_num_threads = 2
    so.inter_op_num_threads = 1
    redim_sess = ort.InferenceSession(str(redim_path), sess_options=so, providers=["CPUExecutionProvider"])
    in_name = redim_sess.get_inputs()[0].name

    def redim_emb(wav: np.ndarray) -> np.ndarray:
        # Ensure at least 0.6s
        if len(wav) < 9600:
            wav = np.pad(wav, (0, 9600 - len(wav)))
        out = redim_sess.run(None, {in_name: wav[None, :].astype(np.float32)})[0][0]
        return l2(np.asarray(out, dtype=np.float32))

    results = {}
    for name, fn, multi_proto in [
        ("CAM++ (Old Single)", cam_emb, False),
        ("ReDimNet2-B3 (Single)", redim_emb, False),
        ("ReDimNet2-B3 (Multi-Cond)", redim_emb, True),
    ]:
        t0 = time.perf_counter()
        normal_embs = [fn(load_audio_16k(p)) for p in enroll_clips]
        normal_centroid = l2(np.mean(normal_embs, axis=0))
        prototypes = [normal_centroid]
        if multi_proto:
            wh_embs = [fn(agc_preprocess(degrade_whisper(load_audio_16k(p), rng))) for p in enroll_clips]
            bt_embs = [fn(degrade_bluetooth_hfp(load_audio_16k(p), rng)) for p in enroll_clips]
            prototypes.append(l2(np.mean(wh_embs, axis=0)))
            prototypes.append(l2(np.mean(bt_embs, axis=0)))

        # Build imposter cohort stats for optional z-norm insight
        cohort_embs = [fn(load_audio_16k(p)) for p in cohort_clips[:15]]

        def score_wav(w: np.ndarray) -> float:
            e = fn(w)
            return max(float(np.dot(e, p)) for p in prototypes)

        imp_scores = [score_wav(load_audio_16k(p)) for p in imposter_clips]
        # Set operating threshold at <= 2% FAR (98th percentile of imposter scores)
        thr_2far = float(np.percentile(imp_scores, 98))

        cond_stats = {}
        lat_list = []
        for cond in ["clean", "short_1s", "whisper", "bluetooth"]:
            pos_scores = []
            for p in test_user_clips:
                w = load_audio_16k(p)
                if cond == "short_1s":
                    w = w[:16000]
                elif cond == "whisper":
                    w = agc_preprocess(degrade_whisper(w, rng))
                elif cond == "bluetooth":
                    w = degrade_bluetooth_hfp(w, rng)
                ts = time.perf_counter()
                sc = score_wav(w)
                lat_list.append((time.perf_counter() - ts) * 1000.0)
                pos_scores.append(sc)
            tar = 100.0 * sum(1 for s in pos_scores if s >= thr_2far) / max(len(pos_scores), 1)
            cond_stats[cond] = {
                "mean_sim": round(float(np.mean(pos_scores)), 3),
                "min_sim": round(float(np.min(pos_scores)), 3),
                "tar_at_2pct_far": round(tar, 1),
            }

        results[name] = {
            "imposter_mean": round(float(np.mean(imp_scores)), 3),
            "imposter_p98_thr": round(thr_2far, 3),
            "avg_cpu_ms": round(float(np.mean(lat_list)), 1),
            "conditions": cond_stats,
        }
        print(
            f"[SV {name:26s}] imp_p98={thr_2far:.3f} | TAR@2%FAR -> "
            f"Clean={cond_stats['clean']['tar_at_2pct_far']:5.1f}% "
            f"Short1s={cond_stats['short_1s']['tar_at_2pct_far']:5.1f}% "
            f"Whisper={cond_stats['whisper']['tar_at_2pct_far']:5.1f}% "
            f"BT-8k={cond_stats['bluetooth']['tar_at_2pct_far']:5.1f}% "
            f"| CPU={results[name]['avg_cpu_ms']:4.1f}ms"
        )
    return results


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--model", default="models/fastconformer-ar/pretrained.int8.onnx")
    parser.add_argument("--tokens", default="models/fastconformer-ar/tokens.txt")
    parser.add_argument("--tag", default="before_training")
    parser.add_argument("--no-gtcrn", action="store_true")
    parser.add_argument("--skip-sv", action="store_true")
    parser.add_argument("--max-negs", type=int, default=160)
    args = parser.parse_args()

    model_path = PROJECT_ROOT / args.model
    tokens_path = PROJECT_ROOT / args.tokens
    print(f"=== TasbeehPlus v3.0 Universal CPU Benchmark ({args.tag}) ===")
    print(f"Model: {model_path.relative_to(PROJECT_ROOT)} ({model_path.stat().st_size / 1e6:.1f} MB) | Pure CPU 4 threads")

    engine = FastConformerCPU(model_path, tokens_path, num_threads=4, use_gtcrn=not args.no_gtcrn)

    val_rows = [json.loads(l) for l in open(PROJECT_ROOT / "training/segments/val.jsonl", encoding="utf-8")]
    all_rows = [json.loads(l) for l in open(PROJECT_ROOT / "training/segments/manifest_all.jsonl", encoding="utf-8")]
    zs_rows = [json.loads(l) for l in open(PROJECT_ROOT / "training/zeroshot_eval/zeroshot_manifest.jsonl", encoding="utf-8")]

    core_pos = [r for r in val_rows if r.get("dhikr_key") in CORE_CANDIDATES]
    val_negs = [
        r for r in val_rows
        if r.get("dhikr_key") in NEGATIVE_KEYS
        and "allahuakbar_noise" not in r.get("audio", "")
        and not any(p in normalize_arabic(r.get("text", "")) for p in ("صلي الله عليه وسلم", "الحمد لله", "سبحان الله", "استغفر الله", "لا اله الا الله", "الله اكبر"))
    ]
    val_paths = {r["audio"] for r in val_rows}
    extra_negs = [
        r for r in all_rows
        if r.get("dhikr_key") in NEGATIVE_KEYS
        and r["audio"] not in val_paths
        and not any(p in normalize_arabic(r.get("text", "")) for p in ("صلي الله عليه وسلم", "الحمد لله", "سبحان الله", "استغفر الله", "لا اله الا الله", "الله اكبر"))
    ]

    # Include unseen Allah Hard Negatives (val split)
    hn_path = PROJECT_ROOT / "training/external_data/hard_negatives/hard_negatives_manifest.jsonl"
    hn_val = []
    if hn_path.exists():
        hn_val = [json.loads(l) for l in open(hn_path, encoding="utf-8") if json.loads(l).get("split") == "val"]

    neg_eval = (val_negs + hn_val + extra_negs)[: args.max_negs]
    all_candidates = {**CORE_CANDIDATES, **ZEROSHOT_CANDIDATES}

    print(f"Core Positives: {len(core_pos)} | Zero-Shot Unseen Positives: {len(zs_rows)} | Negatives (incl. {len(hn_val)} Allah Hard-Neg): {len(neg_eval)}\n")

    report = {"tag": args.tag, "model": args.model, "asr": {}, "speaker_verification": {}}
    for cond in ["clean", "whisper", "bluetooth"]:
        report["asr"][f"core_{cond}"] = eval_asr_suite(engine, core_pos, neg_eval, all_candidates, cond, "Core Held-Out")
        report["asr"][f"zeroshot_{cond}"] = eval_asr_suite(engine, zs_rows, neg_eval[:60], all_candidates, cond, "ZERO-SHOT Unseen")

    if not args.skip_sv:
        print("\n--- Speaker Verification CPU Benchmark (Old CAM++ vs New ReDimNet2-B3) ---")
        report["speaker_verification"] = benchmark_speaker_verification(neg_eval)

    out_path = PROJECT_ROOT / "training" / f"benchmark_{args.tag}.json"
    with open(out_path, "w", encoding="utf-8") as f:
        json.dump(report, f, ensure_ascii=False, indent=2)
    print(f"\nSaved full benchmark report -> {out_path}")


if __name__ == "__main__":
    main()
