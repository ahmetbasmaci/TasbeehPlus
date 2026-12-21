"""
TasbeehPlus — Accuracy & False-Positive Evaluation Harness (Phase A & Phase B)
==============================================================================
Measures exact Recall (Miss Rate), Precision, False Positive Rate (FP/hour),
and Per-Dhikr Confusion Matrix comparing:
  1. Baseline: Free-Text Whisper Greedy Decoding + Arabic Fuzzy Matcher
  2. Closed-Set Whisper Forced-Choice Log-Likelihood Ratio (LLR) Scoring

Runs on both Clean 16kHz audio and simulated Bluetooth Hands-Free (8kHz HFP) audio.
Also automatically includes any user-reported feedback clips in `training/feedback/`.
"""

from __future__ import annotations

import argparse
import base64
import json
import math
import os
import sys
import time
from collections import Counter, defaultdict
from pathlib import Path
from typing import Dict, List, Optional, Tuple

import numpy as np
import soundfile as sf
import torch
import whisper

# Ensure UTF-8 output on Windows consoles
if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")

PROJECT_ROOT = Path(__file__).resolve().parent.parent

# Special tokens from models/whisper-gpu/whisper-encoder.int8.onnx metadata
SOT = 50258
LANG_AR = 50272
TRANSCRIBE = 50359
NO_TIMESTAMPS = 50363
EOT = 50257
PROMPT_PREFIX = [SOT, LANG_AR, TRANSCRIBE, NO_TIMESTAMPS]

# Canonical candidate phrases per dhikr key (matches DB defaults + short spoken forms)
DHIKR_CANDIDATES: Dict[str, List[str]] = {
    "astaghfirullah": [
        " أستغفر الله",
        " أستغفر الله العظيم",
        " أستغفر الله وأتوب إليه",
        " أستغفر الله العظيم وأتوب إليه",
    ],
    "salat_ala_nabi": [
        " اللهم صل على سيدنا محمد",
        " اللهم صل وسلم على نبينا محمد",
        " اللهم صل على محمد",
        " صلى الله عليه وسلم",
        " صلى الله على سيدنا محمد",
    ],
    "la_ilaha_illa_allah": [
        " لا إله إلا الله",
        " لا إله إلا الله وحده لا شريك له",
        " لا إله إلا الله محمد رسول الله",
    ],
    "subhanallah": [
        " سبحان الله",
        " سبحان الله وبحمده",
        " سبحان الله العظيم",
    ],
    "alhamdulillah": [
        " الحمد لله",
        " الحمد لله رب العالمين",
    ],
    "allahuakbar": [
        " الله أكبر",
    ],
    "hawqala": [
        " لا حول ولا قوة إلا بالله",
        " لا حول ولا قوة إلا بالله العلي العظيم",
    ],
}

NEGATIVE_KEYS = {"general_arabic", "negative_speech", "silence_or_noise", "false_positive"}


class ExactWhisperBPE:
    """Exact rank-ordered Whisper BPE tokenizer built purely from whisper-tokens.txt."""

    def __init__(self, tokens_path: Path):
        self.id_to_bytes: Dict[int, bytes] = {}
        self.bytes_to_id: Dict[bytes, int] = {}
        with open(tokens_path, "r", encoding="utf-8") as f:
            for line in f:
                parts = line.strip().split()
                if len(parts) == 2:
                    raw = base64.b64decode(parts[0])
                    tid = int(parts[1])
                    self.id_to_bytes[tid] = raw
                    self.bytes_to_id[raw] = tid

    def encode(self, text: str) -> List[int]:
        raw = text.encode("utf-8")
        if not raw:
            return []
        pieces = [bytes([b]) for b in raw]
        while len(pieces) >= 2:
            best_rank = None
            best_idx = -1
            for i in range(len(pieces) - 1):
                merged = pieces[i] + pieces[i + 1]
                rank = self.bytes_to_id.get(merged)
                if rank is not None and (best_rank is None or rank < best_rank):
                    best_rank = rank
                    best_idx = i
            if best_idx < 0:
                break
            pieces[best_idx] = pieces[best_idx] + pieces[best_idx + 1]
            del pieces[best_idx + 1]
        return [self.bytes_to_id[p] for p in pieces]

    def decode(self, token_ids: List[int]) -> str:
        buf = bytearray()
        for tid in token_ids:
            if tid in self.id_to_bytes:
                buf.extend(self.id_to_bytes[tid])
        return buf.decode("utf-8", errors="ignore").strip()


def load_audio_16k(path: Path) -> np.ndarray:
    audio, sr = sf.read(str(path), dtype="float32")
    if audio.ndim > 1:
        audio = audio.mean(axis=1)
    if sr != 16000:
        ratio = 16000 / sr
        new_len = max(1, int(round(len(audio) * ratio)))
        x_old = np.linspace(0, 1, len(audio), endpoint=False)
        x_new = np.linspace(0, 1, new_len, endpoint=False)
        audio = np.interp(x_new, x_old, audio).astype(np.float32)
    return audio


def degrade_bluetooth_hfp(audio_16k: np.ndarray, rng: np.random.Generator) -> np.ndarray:
    """Simulates Bluetooth Hands-Free Profile (8kHz narrowband + mild mic noise)."""
    # Simple low-pass + downsample 2x + upsample 2x (narrowband 3.4kHz cutoff feel)
    n = len(audio_16k)
    if n < 8:
        return audio_16k
    # 5-tap smoothing filter before 2x decimation
    kernel = np.array([0.1, 0.2, 0.4, 0.2, 0.1], dtype=np.float32)
    lp = np.convolve(audio_16k, kernel, mode="same")
    ds = lp[::2]
    x_ds = np.linspace(0, 1, len(ds), endpoint=False)
    x_up = np.linspace(0, 1, n, endpoint=False)
    hfp = np.interp(x_up, x_ds, ds).astype(np.float32)
    rms = float(np.sqrt(np.mean(hfp ** 2) + 1e-10))
    noise = rng.normal(0.0, rms * 0.08, size=n).astype(np.float32)
    return np.clip(hfp + noise, -1.0, 1.0)


def normalize_arabic(text: str) -> str:
    out = []
    last_space = True
    for ch in text:
        code = ord(ch)
        if 0x064B <= code <= 0x065F or code in (0x0670, 0x0640):
            continue
        if ch in "إأآٱ":
            ch = "ا"
        elif ch in "ىئ":
            ch = "ي"
        elif ch == "ة":
            ch = "ه"
        elif ch == "ؤ":
            ch = "و"
        elif not (0x0621 <= ord(ch) <= 0x064A):
            ch = " "
        if ch == " ":
            if not last_space:
                out.append(" ")
                last_space = True
        else:
            out.append(ch)
            last_space = False
    return "".join(out).strip()


def simple_baseline_match(transcript: str, active_keys: List[str]) -> Optional[str]:
    norm = normalize_arabic(transcript)
    if not norm:
        return None
    best_key = None
    best_len = 0
    for key in active_keys:
        for phrase in DHIKR_CANDIDATES.get(key, []):
            np_phrase = normalize_arabic(phrase)
            if np_phrase and np_phrase in norm and len(np_phrase) > best_len:
                best_key = key
                best_len = len(np_phrase)
    return best_key


class WhisperClosedSetEvaluator:
    """
    Runs Whisper encoder + decoder using PyTorch checkpoint (identical weights to models/whisper-gpu ONNX)
    so we can benchmark GPU speed & exact forced-choice log-likelihood ratios across thousands of clips rapidly.
    """

    def __init__(self, checkpoint_path: Path, tokens_path: Path, device: str = "cuda"):
        self.device = device if (device == "cuda" and torch.cuda.is_available()) else "cpu"
        self.bpe = ExactWhisperBPE(tokens_path)

        ckpt = torch.load(str(checkpoint_path), map_location="cpu", weights_only=False)
        model_name = ckpt.get("base_model", "base")
        self.model = whisper.load_model(model_name, device="cpu")
        if "model_state_dict" in ckpt:
            self.model.load_state_dict(ckpt["model_state_dict"])
        else:
            self.model.load_state_dict(ckpt)
        self.model = self.model.to(self.device).eval()

        # Pre-tokenize all candidate phrases (+ 2x repeated forms)
        self.candidate_specs: List[Tuple[str, str, List[int]]] = []
        for key, phrases in DHIKR_CANDIDATES.items():
            for p in phrases:
                toks = self.bpe.encode(p)
                self.candidate_specs.append((key, p.strip(), toks))

    @torch.inference_mode()
    def score_audio(
        self,
        audio_16k: np.ndarray,
        active_keys: List[str],
    ) -> dict:
        t0 = time.perf_counter()
        # Pad/trim to 30s standard Whisper mel OR tight padded mel (matches sherpa tail_paddings=100)
        padded = whisper.pad_or_trim(audio_16k)
        mel = whisper.log_mel_spectrogram(padded, n_mels=80).unsqueeze(0).to(self.device)

        # 1. Run Whisper encoder ONCE
        audio_features = self.model.encoder(mel)

        # 2. Greedy free-text decode (baseline + unconstrained reference log-prob)
        free_tokens = list(PROMPT_PREFIX)
        free_logprobs: List[float] = []
        for _ in range(28):
            tok_tensor = torch.tensor([free_tokens], dtype=torch.long, device=self.device)
            logits = self.model.decoder(tok_tensor, audio_features)[:, -1, :]
            log_probs = torch.log_softmax(logits, dim=-1)
            next_lp, next_id = torch.max(log_probs, dim=-1)
            tid = int(next_id.item())
            lp = float(next_lp.item())
            free_logprobs.append(lp)
            free_tokens.append(tid)
            if tid == EOT:
                break

        generated_ids = [t for t in free_tokens[len(PROMPT_PREFIX):] if t < 50257]
        free_text = self.bpe.decode(generated_ids)
        free_avg_lp = float(np.mean(free_logprobs)) if free_logprobs else -10.0

        # 3. Single batched teacher-forced forward pass for ALL active candidates + EMPTY hypothesis!
        active_specs = [s for s in self.candidate_specs if s[0] in active_keys]
        seqs: List[List[int]] = [PROMPT_PREFIX + [EOT]]  # index 0 = empty/silence hypothesis
        for _, _, toks in active_specs:
            seqs.append(PROMPT_PREFIX + toks + [EOT])

        max_len = max(len(s) for s in seqs)
        batch_size = len(seqs)
        batch_tokens = torch.full((batch_size, max_len), EOT, dtype=torch.long, device=self.device)
        for i, seq in enumerate(seqs):
            batch_tokens[i, : len(seq)] = torch.tensor(seq, dtype=torch.long)

        # Expand encoder features across batch (zero extra encoder cost!)
        enc_batch = audio_features.expand(batch_size, -1, -1)
        logits_batch = self.model.decoder(batch_tokens, enc_batch)  # [B, max_len, vocab]
        log_probs_batch = torch.log_softmax(logits_batch, dim=-1)

        prefix_len = len(PROMPT_PREFIX)
        # Empty hypothesis score (probability of predicting EOT immediately after prefix)
        empty_lp = float(log_probs_batch[0, prefix_len - 1, EOT].item())

        per_key_best: Dict[str, Tuple[float, str]] = {}
        for idx, (key, phrase, toks) in enumerate(active_specs, start=1):
            target_tokens = toks + [EOT]
            # Position prefix_len - 1 predicts target_tokens[0], etc.
            pos_indices = torch.arange(prefix_len - 1, prefix_len - 1 + len(target_tokens), device=self.device)
            tgt_tensor = torch.tensor(target_tokens, dtype=torch.long, device=self.device)
            token_lps = log_probs_batch[idx, pos_indices, tgt_tensor]
            avg_lp = float(token_lps.mean().item())
            if key not in per_key_best or avg_lp > per_key_best[key][0]:
                per_key_best[key] = (avg_lp, phrase)

        ranked = sorted(per_key_best.items(), key=lambda kv: kv[1][0], reverse=True)
        best_key, (best_lp, best_phrase) = ranked[0]
        second_lp = ranked[1][1][0] if len(ranked) > 1 else -10.0

        elapsed_ms = (time.perf_counter() - t0) * 1000.0
        return {
            "free_text": free_text,
            "free_avg_lp": free_avg_lp,
            "empty_lp": empty_lp,
            "best_key": best_key,
            "best_phrase": best_phrase,
            "best_lp": best_lp,
            "second_lp": second_lp,
            "llr_vs_free": best_lp - free_avg_lp,
            "margin_vs_second": best_lp - second_lp,
            "llr_vs_empty": best_lp - empty_lp,
            "latency_ms": elapsed_ms,
        }


def evaluate_rows(
    evaluator: WhisperClosedSetEvaluator,
    rows: List[dict],
    active_keys: List[str],
    simulate_bt: bool = False,
    min_abs_lp: float = -1.15,
    min_llr_vs_free: float = -0.85,
    min_margin: float = 0.25,
) -> dict:
    rng = np.random.default_rng(42)
    tp = fp = fn = tn = wrong_class = 0
    base_tp = base_fp = base_fn = base_tn = base_wrong = 0
    neg_duration_sec = 0.0
    latencies = []
    errors = []
    raw_records = []

    for row in rows:
        audio_path = PROJECT_ROOT / row["audio"]
        if not audio_path.exists():
            continue
        true_key = row.get("dhikr_key", "general_arabic")
        is_positive = true_key in active_keys
        if not is_positive and true_key not in NEGATIVE_KEYS:
            # Skip dhikrs outside active set when evaluating a subset
            continue

        audio = load_audio_16k(audio_path)
        dur = len(audio) / 16000.0
        if not is_positive:
            neg_duration_sec += dur
        if simulate_bt:
            audio = degrade_bluetooth_hfp(audio, rng)

        res = evaluator.score_audio(audio, active_keys)
        latencies.append(res["latency_ms"])
        raw_records.append((true_key, is_positive, dur, row["audio"], res))

        # Baseline decision
        base_pred = simple_baseline_match(res["free_text"], active_keys)
        if is_positive:
            if base_pred == true_key:
                base_tp += 1
            elif base_pred is None:
                base_fn += 1
            else:
                base_wrong += 1
        else:
            if base_pred is None:
                base_tn += 1
            else:
                base_fp += 1

        # Closed-Set LLR decision
        accept = (
            res["best_lp"] >= min_abs_lp
            and res["llr_vs_free"] >= min_llr_vs_free
            and res["margin_vs_second"] >= min_margin
            and res["llr_vs_empty"] >= 0.15
        )
        pred_key = res["best_key"] if accept else None

        if is_positive:
            if pred_key == true_key:
                tp += 1
            elif pred_key is None:
                fn += 1
                errors.append(("FN", true_key, pred_key, res["free_text"], round(res["best_lp"], 3), round(res["llr_vs_free"], 3), round(res["margin_vs_second"], 3), row["audio"]))
            else:
                wrong_class += 1
                errors.append(("WRONG", true_key, pred_key, res["free_text"], round(res["best_lp"], 3), round(res["llr_vs_free"], 3), round(res["margin_vs_second"], 3), row["audio"]))
        else:
            if pred_key is None:
                tn += 1
            else:
                fp += 1
                errors.append(("FP", true_key, pred_key, res["free_text"], round(res["best_lp"], 3), round(res["llr_vs_free"], 3), round(res["margin_vs_second"], 3), row["audio"]))

    pos_total = tp + fn + wrong_class
    neg_total = tn + fp
    neg_hours = max(neg_duration_sec / 3600.0, 1e-6)

    return {
        "clips_evaluated": pos_total + neg_total,
        "pos_total": pos_total,
        "neg_total": neg_total,
        "neg_duration_sec": round(neg_duration_sec, 1),
        "avg_latency_ms": round(float(np.mean(latencies)) if latencies else 0.0, 1),
        "baseline": {
            "tp": base_tp,
            "fn": base_fn,
            "wrong_class": base_wrong,
            "fp": base_fp,
            "tn": base_tn,
            "recall_pct": round(100.0 * base_tp / max(pos_total, 1), 2),
            "fpr_pct": round(100.0 * base_fp / max(neg_total, 1), 2),
            "fp_per_hour": round(base_fp / neg_hours, 1),
        },
        "closed_set_llr": {
            "tp": tp,
            "fn": fn,
            "wrong_class": wrong_class,
            "fp": fp,
            "tn": tn,
            "recall_pct": round(100.0 * tp / max(pos_total, 1), 2),
            "fpr_pct": round(100.0 * fp / max(neg_total, 1), 2),
            "fp_per_hour": round(fp / neg_hours, 1),
        },
        "errors": errors,
        "raw_records": raw_records,
    }


def sweep_thresholds(raw_records: list) -> dict:
    """Finds optimal (min_abs_lp, min_llr_vs_free, min_margin) minimizing FP first, then maximizing Recall."""
    best = None
    for abs_lp in [-0.6, -0.8, -1.0, -1.2, -1.5, -1.8, -2.2]:
        for llr in [-0.25, -0.45, -0.65, -0.85, -1.10, -1.40]:
            for margin in [0.15, 0.25, 0.40, 0.60]:
                tp = fp = fn = wrong = tn = 0
                for true_key, is_pos, _, _, res in raw_records:
                    accept = (
                        res["best_lp"] >= abs_lp
                        and res["llr_vs_free"] >= llr
                        and res["margin_vs_second"] >= margin
                        and res["llr_vs_empty"] >= 0.10
                    )
                    pred = res["best_key"] if accept else None
                    if is_pos:
                        if pred == true_key:
                            tp += 1
                        elif pred is None:
                            fn += 1
                        else:
                            wrong += 1
                    else:
                        if pred is None:
                            tn += 1
                        else:
                            fp += 1
                pos = max(tp + fn + wrong, 1)
                neg = max(tn + fp, 1)
                recall = tp / pos
                fpr = fp / neg
                # Heavily penalize false positives + wrong class
                obj = recall - 4.0 * fpr - 2.0 * (wrong / pos)
                cand = {
                    "min_abs_lp": abs_lp,
                    "min_llr_vs_free": llr,
                    "min_margin": margin,
                    "tp": tp,
                    "fn": fn,
                    "wrong": wrong,
                    "fp": fp,
                    "tn": tn,
                    "recall_pct": round(100 * recall, 2),
                    "fpr_pct": round(100 * fpr, 2),
                    "obj": obj,
                }
                if best is None or cand["obj"] > best["obj"]:
                    best = cand
    return best


def main():
    parser = argparse.ArgumentParser(description="TasbeehPlus Accuracy & Closed-Set LLR Benchmark")
    parser.add_argument("--extra-negatives", type=int, default=150, help="Extra general Arabic clips to stress-test FP/hr")
    parser.add_argument("--bluetooth", action="store_true", help="Also evaluate simulated Bluetooth HFP 8kHz audio")
    args = parser.parse_args()

    ckpt_path = PROJECT_ROOT / "training" / "checkpoints" / "tasbeeh-whisper-base-best.pt"
    if not ckpt_path.exists():
        # Find any .pt checkpoint
        pts = sorted((PROJECT_ROOT / "training" / "checkpoints").glob("*.pt"))
        if not pts:
            raise FileNotFoundError("No Whisper checkpoint found in training/checkpoints/")
        ckpt_path = pts[-1]

    tokens_path = PROJECT_ROOT / "models" / "whisper-gpu" / "whisper-tokens.txt"
    print(f"Loading model checkpoint: {ckpt_path.name}")
    evaluator = WhisperClosedSetEvaluator(ckpt_path, tokens_path, device="cuda")
    print(f"Running on device: {evaluator.device}")

    val_rows = [json.loads(l) for l in open(PROJECT_ROOT / "training" / "segments" / "val.jsonl", encoding="utf-8")]
    all_rows = [json.loads(l) for l in open(PROJECT_ROOT / "training" / "segments" / "manifest_all.jsonl", encoding="utf-8")]

    val_audios = {r["audio"] for r in val_rows}
    extra_negs = [
        r for r in all_rows
        if r.get("dhikr_key") in NEGATIVE_KEYS and r["audio"] not in val_audios
    ][: args.extra_negatives]

    # Include any user feedback clips if present
    feedback_rows = []
    fb_manifest = PROJECT_ROOT / "training" / "feedback" / "feedback_manifest.jsonl"
    if fb_manifest.exists():
        for line in open(fb_manifest, encoding="utf-8"):
            line = line.strip()
            if line:
                feedback_rows.append(json.loads(line))

    eval_set = val_rows + extra_negs + feedback_rows
    active_keys = list(DHIKR_CANDIDATES.keys())

    print(f"\nEvaluating {len(eval_set)} clips (val={len(val_rows)}, extra_neg={len(extra_negs)}, feedback={len(feedback_rows)})...")
    clean_res = evaluate_rows(evaluator, eval_set, active_keys, simulate_bt=False)
    best_clean = sweep_thresholds(clean_res["raw_records"])

    print("\n================ CLEAN 16kHz AUDIO ================")
    print(f"Clips: {clean_res['clips_evaluated']} (pos={clean_res['pos_total']}, neg={clean_res['neg_total']}, neg_sec={clean_res['neg_duration_sec']}s)")
    print(f"Avg GPU latency: {clean_res['avg_latency_ms']} ms")
    print("Baseline (Free-Text Whisper):", clean_res["baseline"])
    print("Closed-Set LLR (default)   :", clean_res["closed_set_llr"])
    print("Closed-Set LLR (calibrated):", best_clean)
    if clean_res["errors"]:
        print("Sample errors (up to 10):")
        for e in clean_res["errors"][:10]:
            print(" ", e)

    report = {
        "clean": {k: v for k, v in clean_res.items() if k != "raw_records"},
        "clean_calibrated": best_clean,
    }

    if args.bluetooth:
        print("\nEvaluating simulated Bluetooth HFP 8kHz audio...")
        bt_res = evaluate_rows(
            evaluator,
            eval_set,
            active_keys,
            simulate_bt=True,
            min_abs_lp=best_clean["min_abs_lp"],
            min_llr_vs_free=best_clean["min_llr_vs_free"],
            min_margin=best_clean["min_margin"],
        )
        best_bt = sweep_thresholds(bt_res["raw_records"])
        print("\n================ BLUETOOTH HFP 8kHz ================")
        print("Baseline (Free-Text Whisper):", bt_res["baseline"])
        print("Closed-Set LLR (calibrated):", bt_res["closed_set_llr"])
        print("Closed-Set LLR (BT optimal):", best_bt)
        if bt_res["errors"]:
            print("Sample BT errors (up to 10):")
            for e in bt_res["errors"][:10]:
                print(" ", e)
        report["bluetooth_hfp"] = {k: v for k, v in bt_res.items() if k != "raw_records"}
        report["bluetooth_optimal"] = best_bt

    out_path = PROJECT_ROOT / "training" / "eval_report.json"
    with open(out_path, "w", encoding="utf-8") as f:
        json.dump(report, f, ensure_ascii=False, indent=2)
    print(f"\nSaved full evaluation report to: {out_path}")


if __name__ == "__main__":
    main()
