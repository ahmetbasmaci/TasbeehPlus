"""
Second fine-tuning stage: tasbeeh said fast, back to back, whispered, fading in volume, or over fan noise.

Starts from the shipped checkpoint and writes a CANDIDATE (models/fastconformer-ar-candidate/), which replaces
the shipped model only after count_bench shows it counts better. Held-out material (segments/val.jsonl and the
second halves made by build_real_repeats.py) is never loaded here.
"""

from __future__ import annotations

import json
import math
import random
import shutil
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor

import librosa
import numpy as np
import torch
import torch.nn as nn

from train_fastconformer_universal import (
    BLANK_ID,
    OUT_DIR,
    PROJECT_ROOT,
    apply_spec_augment,
    augment_multi_condition,
    cer_eval,
    clean_target_text,
    compute_fbank_80,
    export_int8,
    load_audio_16k,
    load_nemo_weights_and_tokenizer,
)

SR = 16000
EPOCHS = 4
BATCH = 4
GRAD_ACCUM = 8
LEARNING_RATE = 2e-5
RATES = (1.0, 1.25, 1.5, 1.75, 2.0, 2.25)
MAX_SECONDS = 9.0
# Share of the new weights in the exported model. The pure fine-tune heard "الله أكبر" in ordinary speech;
# blended with the previous weights it kept the gains without the false counts (count_bench).
BLEND = 0.7
CANDIDATE_DIR = PROJECT_ROOT / "models/fastconformer-ar-candidate"
CHECKPOINTS = PROJECT_ROOT / "training/checkpoints"
NOT_DHIKR = {"general_arabic", "negative_speech", "silence_or_noise"}
rng = np.random.default_rng(7)


def read_rows(relative: str) -> list[dict]:
    rows = [json.loads(l) for l in open(PROJECT_ROOT / relative, encoding="utf-8") if l.strip()]
    for r in rows:
        r["text"] = clean_target_text(r.get("text", ""))
    return [r for r in rows if r["text"] and r.get("split") != "val" and (PROJECT_ROOT / r["audio"]).exists()]


def tempo(audio: np.ndarray, rate: float) -> np.ndarray:
    """Pitch-preserving, so fast tasbeeh does not turn into a chipmunk."""
    if rate == 1.0:
        return audio
    stages = f"atempo={rate}" if rate <= 2 else f"atempo=2.0,atempo={rate / 2}"
    cmd = ["ffmpeg", "-v", "error", "-f", "f32le", "-ar", str(SR), "-ac", "1", "-i", "-", "-af", stages,
           "-f", "f32le", "-ar", str(SR), "-ac", "1", "-"]
    raw = subprocess.run(cmd, input=audio.astype(np.float32).tobytes(), stdout=subprocess.PIPE, check=True).stdout
    return np.frombuffer(raw, dtype=np.float32).copy()


def fast_library(rows: list[dict]) -> dict[str, list[dict]]:
    """Every short dhikr clip at every speed, grouped by its text."""
    clips = []
    for r in rows:
        audio, _ = librosa.effects.trim(load_audio_16k(PROJECT_ROOT / r["audio"]), top_db=30)
        if 0.3 * SR < len(audio) < 5 * SR:
            clips.append((r["text"], audio / max(1e-4, np.abs(audio).max()) * 0.7))
    with ThreadPoolExecutor(6) as pool:
        versions = list(pool.map(lambda c: [tempo(c[1], rate) for rate in RATES], clips))
    library: dict[str, list[dict]] = {}
    for (text, _), audio in zip(clips, versions):
        library.setdefault(text, []).append({"text": text, "audio": audio})
    return library


def compose(library: dict[str, list[dict]]) -> tuple[np.ndarray, str]:
    """One breath of tasbeeh: 2-9 repetitions, usually of one dhikr, each running into the next."""
    texts = list(library)
    voices = library[texts[rng.integers(len(texts))]]
    clip = voices[rng.integers(len(voices))]
    speed = int(rng.integers(len(RATES)))
    out, said = np.zeros(0, np.float32), []
    for _ in range(int(rng.integers(2, 10))):
        if rng.random() < 0.08:
            voices = library[texts[rng.integers(len(texts))]]
            clip = voices[rng.integers(len(voices))]
        near = int(np.clip(speed + rng.integers(-1, 2), 0, len(RATES) - 1))
        part = clip["audio"][near] * 10 ** (rng.uniform(-4, 4) / 20)
        if len(out) + len(part) > MAX_SECONDS * SR:
            break
        overlap = min(int(rng.uniform(0, 0.06) * SR), len(part) // 4, len(out) // 4) if rng.random() < 0.7 else 0
        if overlap:
            fade = np.linspace(0, 1, overlap, dtype=np.float32)
            out[-overlap:] = out[-overlap:] * (1 - fade) + part[:overlap] * fade
            part = part[overlap:]
        elif len(out):
            out = np.concatenate([out, np.zeros(int(rng.uniform(0, 0.25) * SR), np.float32)])
        out = np.concatenate([out, part.astype(np.float32)])
        said.append(clip["text"])
    if not said:
        return clip["audio"][-1], clip["text"]
    # The live window often opens in the middle of silence or right at the voice.
    return np.concatenate([np.zeros(int(rng.uniform(0, 0.3) * SR), np.float32), out]), " ".join(said)


def whisper(audio: np.ndarray) -> np.ndarray:
    """Keeps the shape of the mouth, replaces the vocal cords with breath."""
    spec = np.abs(librosa.stft(audio, n_fft=512, hop_length=128))
    kernel = np.hanning(11) / np.hanning(11).sum()
    envelope = np.apply_along_axis(np.convolve, 0, spec, kernel, mode="same")
    breath = rng.normal(size=envelope.shape) + 1j * rng.normal(size=envelope.shape)
    tilt = np.linspace(rng.uniform(0.1, 0.4), 1.0, envelope.shape[0])[:, None] ** 0.7
    out = librosa.istft(envelope * tilt * breath, hop_length=128, length=len(audio))
    return (out / max(1e-4, np.abs(out).max()) * rng.uniform(0.05, 0.4)).astype(np.float32)


def fan(audio: np.ndarray, snr_db: float) -> np.ndarray:
    width = int(rng.integers(2, 12))
    noise = np.convolve(rng.normal(size=len(audio)), np.ones(width) / width, mode="same").astype(np.float32)
    level = np.sqrt(np.mean(audio**2) + 1e-10) / (np.sqrt(np.mean(noise**2)) * 10 ** (snr_db / 20))
    return audio + noise * level


def fading(audio: np.ndarray) -> np.ndarray:
    """A voice that sinks and comes back within one breath."""
    points = rng.uniform(-18, 0, int(rng.integers(2, 6)))
    curve = np.interp(np.linspace(0, 1, len(audio)), np.linspace(0, 1, len(points)), points)
    return audio * (10 ** (curve / 20)).astype(np.float32)


def rough(audio: np.ndarray, already_whispered: bool = False) -> np.ndarray:
    if not already_whispered and rng.random() < 0.22:
        audio = whisper(audio)
    if rng.random() < 0.5:
        audio = fading(audio)
    if rng.random() < 0.45:
        audio = fan(audio, rng.uniform(0, 22))
    return np.clip(audio, -1, 1)


def epoch_items(general, dhikr, quran, hard, real, library) -> list[tuple]:
    items = [("plain", r) for r in random.sample(general, min(700, len(general)))]
    items += [("plain", r) for r in random.sample(quran, min(200, len(quran)))]
    items += [("plain", r) for r in hard + random.sample(dhikr, min(350, len(dhikr)))]
    items += [("compose", None)] * 1300
    items += [("real", r) for r in real] * 3
    random.shuffle(items)
    return items


def render(kind: str, row: dict | None, library) -> tuple[np.ndarray, str]:
    if kind == "compose":
        audio, text = compose(library)
        return rough(audio), text
    audio = load_audio_16k(PROJECT_ROOT / row["audio"])
    if kind == "real":
        return rough(audio * 10 ** (rng.uniform(-10, 3) / 20), row["whisper"]), row["text"]
    if rng.random() < 0.12:
        return rough(audio), row["text"]
    return augment_multi_condition(audio, rng), row["text"]


def main() -> None:
    sys.stdout.reconfigure(encoding="utf-8", line_buffering=True)
    random.seed(7)
    torch.manual_seed(7)
    started = time.perf_counter()
    model, sp = load_nemo_weights_and_tokenizer()
    previous = torch.load(CHECKPOINTS / "tasbeeh-fastconformer-ar-best.pt", map_location="cpu", weights_only=True)
    model.load_state_dict(previous)

    base = [r for r in read_rows("training/segments/train.jsonl") if 0.45 < float(r.get("duration_sec") or 0) < 10.5]
    general = [r for r in base if r["dhikr_key"] in NOT_DHIKR]
    dhikr = [r for r in base if r["dhikr_key"] not in NOT_DHIKR]
    quran = read_rows("training/external_data/quran_tartil/quran_manifest.jsonl")
    hard = read_rows("training/external_data/hard_negatives/hard_negatives_manifest.jsonl")
    real = read_rows("training/segments/real_repeats/manifest.jsonl")
    val = read_rows("training/segments/val.jsonl")
    library = fast_library([r for r in dhikr if not r.get("is_augmented")])
    print(f"general={len(general)} dhikr={len(dhikr)} quran={len(quran)} hard={len(hard)} real={len(real)} "
          f"fast library={sum(map(len, library.values()))} clips of {len(library)} texts, {time.perf_counter() - started:.0f}s")

    model.cuda()
    print(f"[start] val CER {cer_eval(model, sp, val, 'cuda'):.2f}%")
    for part in [model.encoder.pre_encode, *model.encoder.layers[:6]]:
        for p in part.parameters():
            p.requires_grad_(False)
    params = [p for p in model.parameters() if p.requires_grad]
    optimizer = torch.optim.AdamW(params, lr=LEARNING_RATE, weight_decay=1e-2)
    steps = EPOCHS * math.ceil(len(epoch_items(general, dhikr, quran, hard, real, library)) / (BATCH * GRAD_ACCUM))
    schedule = torch.optim.lr_scheduler.OneCycleLR(optimizer, LEARNING_RATE, total_steps=steps + 2, pct_start=0.1)
    ctc = nn.CTCLoss(blank=BLANK_ID, zero_infinity=True)

    for epoch in range(1, EPOCHS + 1):
        t0, losses, skipped = time.perf_counter(), [], 0
        model.train()
        for m in model.modules():
            if isinstance(m, nn.BatchNorm1d):
                m.eval()  # small batches would corrupt the running statistics
        items = epoch_items(general, dhikr, quran, hard, real, library)
        batches = [items[i : i + BATCH] for i in range(0, len(items), BATCH)]
        for n, batch in enumerate(batches, 1):
            feats, targets = [], []
            for kind, row in batch:
                audio, text = render(kind, row, library)
                tokens = [t for t in sp.encode(text) if 0 < t < BLANK_ID]
                fb = compute_fbank_80(audio)
                doubled = sum(a == b for a, b in zip(tokens, tokens[1:]))
                if not tokens or fb.shape[1] // 8 < len(tokens) + doubled + 1:
                    skipped += 1
                    continue
                feats.append(apply_spec_augment(fb, rng) if rng.random() < 0.4 else fb)
                targets.append(tokens)
            if feats:
                x = np.zeros((len(feats), 80, max(f.shape[1] for f in feats)), np.float32)
                for i, f in enumerate(feats):
                    x[i, :, : f.shape[1]] = f
                lengths = torch.tensor([f.shape[1] for f in feats], device="cuda")
                with torch.amp.autocast("cuda", dtype=torch.bfloat16):
                    log_probs, out_lens = model.forward_with_lengths(torch.from_numpy(x).cuda(), lengths)
                flat = torch.tensor([t for seq in targets for t in seq], device="cuda")
                loss = ctc(log_probs.float().transpose(0, 1), flat, out_lens, torch.tensor([len(t) for t in targets], device="cuda"))
                if torch.isfinite(loss):
                    (loss / GRAD_ACCUM).backward()
                    losses.append(loss.item())
            if n % GRAD_ACCUM == 0 or n == len(batches):
                nn.utils.clip_grad_norm_(params, 2.0)
                optimizer.step()
                optimizer.zero_grad(set_to_none=True)
                schedule.step()
            if n % 200 == 0:
                print(f"  epoch {epoch} {n}/{len(batches)} loss={np.mean(losses[-200:]):.3f} {time.perf_counter() - t0:.0f}s")
        print(f"[epoch {epoch}/{EPOCHS}] loss={np.mean(losses):.3f} skipped={skipped} "
              f"val CER {cer_eval(model, sp, val, 'cuda'):.2f}% {time.perf_counter() - t0:.0f}s")

    tuned = {k: v.cpu() for k, v in model.state_dict().items()}
    blended = {k: old + (tuned[k] - old) * BLEND if old.is_floating_point() else old for k, old in previous.items()}
    model.load_state_dict(blended)
    torch.save(blended, CHECKPOINTS / "tasbeeh-fast-candidate.pt")

    CANDIDATE_DIR.mkdir(parents=True, exist_ok=True)
    for name in ("tokens.txt", "fbank_mel_80.bin"):
        shutil.copy2(OUT_DIR / name, CANDIDATE_DIR / name)
    export_int8(model.cpu().eval(), CANDIDATE_DIR / "model.int8.onnx")
    print(f"[done] {CANDIDATE_DIR} in {(time.perf_counter() - started) / 60:.1f} min")


if __name__ == "__main__":
    main()
