"""
TasbeehPlus - Local PyTorch GPU Fine-Tuning for OpenAI Whisper
Trains directly on OpenAI's native Whisper model so the saved .pt checkpoint
can be exported seamlessly to sherpa-onnx (encoder.onnx, decoder.onnx, tokens.txt).
"""

from __future__ import annotations

import json
import math
import random
from pathlib import Path
from typing import Any

import numpy as np
import soundfile as sf
import torch
import torch.nn as nn
from torch.utils.data import DataLoader, Dataset
import whisper
from whisper.tokenizer import get_tokenizer


PROJECT_ROOT = Path(__file__).resolve().parent.parent
CONFIG_PATH = PROJECT_ROOT / "training" / "config.json"


def load_config() -> dict[str, Any]:
    with open(CONFIG_PATH, "r", encoding="utf-8") as f:
        return json.load(f)


class TasbeehWhisperDataset(Dataset):
    def __init__(self, manifest_path: Path, language: str = "ar", multilingual: bool = True) -> None:
        self.rows: list[dict[str, Any]] = []
        with open(manifest_path, "r", encoding="utf-8") as f:
            for line in f:
                line = line.strip()
                if line:
                    self.rows.append(json.loads(line))

        self.tokenizer = get_tokenizer(multilingual=multilingual, language=language, task="transcribe")
        self.sot_sequence = list(self.tokenizer.sot_sequence_including_notimestamps)
        self.eot = self.tokenizer.eot

    def __len__(self) -> int:
        return len(self.rows)

    def __getitem__(self, idx: int) -> tuple[torch.Tensor, list[int], list[int]]:
        row = self.rows[idx]
        audio_path = PROJECT_ROOT / row["audio"]
        audio, sr = sf.read(str(audio_path), dtype="float32")
        if audio.ndim > 1:
            audio = audio.mean(axis=1)
        if sr != 16000:
            raise ValueError(f"Expected 16kHz audio, got {sr} for {audio_path}")

        audio = whisper.pad_or_trim(audio)
        mel = whisper.log_mel_spectrogram(audio)  # [80, 3000]

        text = row["text"].strip()
        text_tokens = self.tokenizer.encode(f" {text}") if text else []

        # Decoder input: SOT sequence + text tokens
        dec_in = self.sot_sequence + text_tokens
        # Target labels: ignore SOT prefix (-100), predict text tokens + EOT
        labels = [-100] * (len(self.sot_sequence) - 1) + text_tokens + [self.eot]

        return mel, dec_in, labels


def collate_fn(batch: list[tuple[torch.Tensor, list[int], list[int]]], eot_id: int) -> tuple[torch.Tensor, torch.Tensor, torch.Tensor]:
    mels = torch.stack([b[0] for b in batch], dim=0)
    max_len = max(len(b[1]) for b in batch)

    dec_inputs = torch.full((len(batch), max_len), fill_value=eot_id, dtype=torch.long)
    labels = torch.full((len(batch), max_len), fill_value=-100, dtype=torch.long)

    for i, (_, dec_in, lbl) in enumerate(batch):
        dec_inputs[i, : len(dec_in)] = torch.tensor(dec_in, dtype=torch.long)
        labels[i, : len(lbl)] = torch.tensor(lbl, dtype=torch.long)

    return mels, dec_inputs, labels


@torch.no_grad()
def evaluate(model: whisper.Whisper, loader: DataLoader, device: torch.device, loss_fn: nn.Module) -> float:
    model.eval()
    total_loss = 0.0
    batches = 0
    for mels, dec_in, labels in loader:
        mels = mels.to(device)
        dec_in = dec_in.to(device)
        labels = labels.to(device)
        logits = model(mels, dec_in)
        loss = loss_fn(logits.reshape(-1, logits.size(-1)), labels.reshape(-1))
        total_loss += float(loss.item())
        batches += 1
    model.train()
    return total_loss / max(1, batches)


def main() -> None:
    cfg = load_config()
    tcfg = cfg["training"]

    seed = int(tcfg["seed"])
    random.seed(seed)
    np.random.seed(seed)
    torch.manual_seed(seed)
    if torch.cuda.is_available():
        torch.cuda.manual_seed_all(seed)

    device = torch.device("cuda" if torch.cuda.is_available() else "cpu")
    print(f"[TRAIN] Device: {device} ({torch.cuda.get_device_name(0) if device.type == 'cuda' else 'CPU'})")

    seg_dir = PROJECT_ROOT / cfg["paths"]["segments_dir"]
    ckpt_dir = PROJECT_ROOT / cfg["paths"]["checkpoints_dir"]
    ckpt_dir.mkdir(parents=True, exist_ok=True)

    train_ds = TasbeehWhisperDataset(seg_dir / "train.jsonl", language=cfg["dataset"]["language"])
    val_ds = TasbeehWhisperDataset(seg_dir / "val.jsonl", language=cfg["dataset"]["language"])
    print(f"[TRAIN] Loaded train={len(train_ds)}, val={len(val_ds)} samples")

    eot_id = train_ds.eot
    train_loader = DataLoader(
        train_ds,
        batch_size=int(tcfg["batch_size"]),
        shuffle=True,
        collate_fn=lambda b: collate_fn(b, eot_id),
    )
    val_loader = DataLoader(
        val_ds,
        batch_size=int(tcfg["batch_size"]),
        shuffle=False,
        collate_fn=lambda b: collate_fn(b, eot_id),
    )

    model_name = tcfg["base_model"]
    print(f"[TRAIN] Loading OpenAI Whisper '{model_name}'...")
    model = whisper.load_model(model_name, device=device)

    # Freeze conv stem + early encoder blocks to preserve general Arabic capability and prevent overfitting
    freeze_layers = int(tcfg.get("freeze_encoder_layers", 2))
    for param in model.encoder.conv1.parameters():
        param.requires_grad = False
    for param in model.encoder.conv2.parameters():
        param.requires_grad = False
    for idx, block in enumerate(model.encoder.blocks):
        if idx < freeze_layers:
            for param in block.parameters():
                param.requires_grad = False

    trainable_params = [p for p in model.parameters() if p.requires_grad]
    total_p = sum(p.numel() for p in model.parameters())
    train_p = sum(p.numel() for p in trainable_params)
    print(f"[TRAIN] Trainable parameters: {train_p:,} / {total_p:,} ({100.0 * train_p / total_p:.1f}%)")

    optimizer = torch.optim.AdamW(
        trainable_params,
        lr=float(tcfg["learning_rate"]),
        weight_decay=float(tcfg["weight_decay"]),
    )
    loss_fn = nn.CrossEntropyLoss(ignore_index=-100)
    scaler = torch.amp.GradScaler("cuda", enabled=(device.type == "cuda"))

    epochs = int(tcfg["epochs"])
    grad_accum = int(tcfg["gradient_accumulation_steps"])
    total_steps = max(1, math.ceil(len(train_loader) / grad_accum) * epochs)
    warmup = min(int(tcfg["warmup_steps"]), max(1, total_steps // 5))

    def lr_lambda(step: int) -> float:
        if step < warmup:
            return float(step + 1) / float(max(1, warmup))
        progress = (step - warmup) / float(max(1, total_steps - warmup))
        return max(0.1, 0.5 * (1.0 + math.cos(math.pi * progress)))

    scheduler = torch.optim.lr_scheduler.LambdaLR(optimizer, lr_lambda)

    initial_val = evaluate(model, val_loader, device, loss_fn)
    print(f"[EPOCH 0] Initial val_loss = {initial_val:.4f}")

    best_val = initial_val
    best_ckpt_path = ckpt_dir / f"{tcfg['output_model_name']}.pt"

    def save_openai_checkpoint(path: Path) -> None:
        # Save in exact OpenAI whisper.load_model() compatible format!
        payload = {
            "dims": model.dims.__dict__,
            "model_state_dict": {k: v.detach().cpu() for k, v in model.state_dict().items()},
        }
        torch.save(payload, str(path))

    # Save initial baseline if nothing improves (safety net)
    save_openai_checkpoint(best_ckpt_path)

    global_step = 0
    for epoch in range(1, epochs + 1):
        model.train()
        running_loss = 0.0
        optimizer.zero_grad(set_to_none=True)

        for step, (mels, dec_in, labels) in enumerate(train_loader, start=1):
            mels = mels.to(device)
            dec_in = dec_in.to(device)
            labels = labels.to(device)

            with torch.amp.autocast("cuda", enabled=(device.type == "cuda")):
                logits = model(mels, dec_in)
                loss = loss_fn(logits.reshape(-1, logits.size(-1)), labels.reshape(-1)) / grad_accum

            scaler.scale(loss).backward()
            running_loss += float(loss.item()) * grad_accum

            if step % grad_accum == 0 or step == len(train_loader):
                scaler.unscale_(optimizer)
                torch.nn.utils.clip_grad_norm_(trainable_params, 1.0)
                scaler.step(optimizer)
                scaler.update()
                optimizer.zero_grad(set_to_none=True)
                scheduler.step()
                global_step += 1

        avg_train = running_loss / max(1, len(train_loader))
        val_loss = evaluate(model, val_loader, device, loss_fn)
        marker = ""
        if val_loss < best_val:
            best_val = val_loss
            save_openai_checkpoint(best_ckpt_path)
            marker = "  <-- saved best"
        print(f"[EPOCH {epoch:02d}/{epochs}] train_loss={avg_train:.4f} | val_loss={val_loss:.4f}{marker}")

    # Comprehensive sanity check on validation clips (Dhikr accuracy + Normal Speech False Positive Rate)
    print("\n[VERIFY] Reloading best checkpoint for sanity check on validation clips:", flush=True)
    best_model = whisper.load_model(str(best_ckpt_path), device=device)
    dhikr_keywords = ("سبحان الله", "الحمد لله", "الله اكبر", "الله أكبر", "اللهم صل", "صلى الله", "استغفر الله", "أستغفر الله", "لا اله الا الله", "لا إله إلا الله")

    neg_rows = [r for r in val_ds.rows if r.get("dhikr_key") in {"general_arabic", "negative_speech", "silence_or_noise"}]
    pos_rows = [r for r in val_ds.rows if r.get("dhikr_key") not in {"general_arabic", "negative_speech", "silence_or_noise"}]

    print(f"  [DHIKR SAMPLES] Testing {min(12, len(pos_rows))} held-out dhikr clips:", flush=True)
    for row in pos_rows[:12]:
        audio_path = PROJECT_ROOT / row["audio"]
        out = best_model.transcribe(str(audio_path), language="ar", fp16=(device.type == "cuda"))
        pred = out["text"].strip()
        print(f"    ({row.get('dhikr_key')}) Expected: {row['text']} | Predicted: {pred}", flush=True)

    fp_count = 0
    neg_tested = neg_rows[:20]
    print(f"  [NORMAL SPEECH FPR] Testing {len(neg_tested)} held-out normal Arabic clips:", flush=True)
    for row in neg_tested:
        audio_path = PROJECT_ROOT / row["audio"]
        out = best_model.transcribe(str(audio_path), language="ar", fp16=(device.type == "cuda"))
        pred = out["text"].strip()
        is_fp = any(kw in pred for kw in dhikr_keywords) and not any(kw in row["text"] for kw in dhikr_keywords)
        if is_fp:
            fp_count += 1
        tag = " [FALSE POSITIVE!]" if is_fp else " [OK]"
        print(f"    ({row.get('dhikr_key')}) Expected: {row['text'][:55]} | Predicted: {pred[:55]}{tag}", flush=True)

    if neg_tested:
        print(f"  [SUMMARY] Normal Speech False Positive Rate: {fp_count}/{len(neg_tested)} ({100.0 * fp_count / len(neg_tested):.1f}%)", flush=True)

    print(f"[DONE] Saved fine-tuned OpenAI-format Whisper checkpoint: {best_ckpt_path}", flush=True)


if __name__ == "__main__":
    main()
