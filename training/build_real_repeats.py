"""
Turns long recordings of one dhikr repeated a known number of times into training and test material.

Every repetition is located by aligning the known text with the audio (CTC Viterbi). The first half of each
recording is cut into short training clips; the second half goes to `count_eval` and is NEVER trained on.
Run after build_count_eval.py, which rewrites the count_eval manifest.
"""

from __future__ import annotations

import json
import sys

import numpy as np
import soundfile as sf
import torch

from train_fastconformer_universal import BLANK_ID, PROJECT_ROOT, compute_fbank_80, load_nemo_weights_and_tokenizer

import librosa

RAW = PROJECT_ROOT / "training/raw_audio"
OUT = PROJECT_ROOT / "training/segments/real_repeats"
EVAL = PROJECT_ROOT / "training/count_eval"
CHECKPOINT = PROJECT_ROOT / "training/checkpoints/tasbeeh-fastconformer-ar-best.pt"
SR = 16000
# (recording, name, dhikr key, spoken text, repetitions counted by the speaker, suite)
RECORDINGS = [
    ("33 استغفر الله واتوب إاليه سريع", "fast_astaghfirullah", "astaghfirullah", "أستغفر الله وأتوب إليه", 33, "real_fast"),
    ("33ستغفر الله واتوب إاليه همس", "whisper_astaghfirullah", "astaghfirullah", "أستغفر الله وأتوب إليه", 33, "real_whisper"),
    ("لا إله إلا الله سريع 33", "fast_la_ilaha_illa_allah", "la_ilaha_illa_allah", "لا إله إلا الله", 33, "real_fast"),
    ("اللهم صل وسلم على نبينا محمد سريع 33", "fast_salat_ala_nabi", "salat_ala_nabi", "اللهم صل وسلم على نبينا محمد", 33, "real_fast"),
]


def align(log_probs: np.ndarray, tokens: list[int]) -> np.ndarray:
    """First frame of every token on the best CTC path."""
    states = [BLANK_ID]
    for t in tokens:
        states += [t, BLANK_ID]
    frames, n = len(log_probs), len(states)
    score = np.full(n, -np.inf)
    score[:2] = log_probs[0, states[:2]]
    back = np.zeros((frames, n), np.int8)
    ids = np.array(states)
    skip_ok = np.zeros(n, bool)
    skip_ok[2:] = (ids[2:] != BLANK_ID) & (ids[2:] != ids[:-2])
    for f in range(1, frames):
        step = np.concatenate([[-np.inf], score[:-1]])
        skip = np.where(skip_ok, np.concatenate([[-np.inf, -np.inf], score[:-2]]), -np.inf)
        options = np.stack([score, step, skip])
        back[f] = options.argmax(0)
        score = options.max(0) + log_probs[f, ids]
    state = n - 1 if score[-1] >= score[-2] else n - 2
    first = np.zeros(len(tokens), int)
    for f in range(frames - 1, -1, -1):
        if state % 2:
            first[state // 2] = f
        state -= int(back[f, state])
    return first


def main() -> None:
    sys.stdout.reconfigure(encoding="utf-8")
    model, sp = load_nemo_weights_and_tokenizer()
    model.load_state_dict(torch.load(CHECKPOINT, map_location="cpu", weights_only=True))
    model.eval()
    OUT.mkdir(parents=True, exist_ok=True)
    for old in OUT.glob("*.wav"):
        old.unlink()
    train, tests = [], []
    for stem, name, key, text, reps, suite in RECORDINGS:
        audio, sr = sf.read(str(RAW / f"{stem}.ogg"), dtype="float32")
        audio = librosa.resample(audio, orig_sr=sr, target_sr=SR)
        full = f"real_{name}.wav"
        sf.write(str(EVAL / full), audio, SR, subtype="PCM_16")
        tests.append({"file": full, "suite": suite, "events": [{"key": key, "end": None}] * reps,
                      "seconds": round(len(audio) / SR, 2)})
        feats = torch.from_numpy(compute_fbank_80(audio))[None]
        with torch.inference_mode():
            lp = model(feats, torch.tensor([feats.shape[2]]))[0].numpy()
        phrase = [t for t in sp.encode(text) if 0 < t < BLANK_ID]
        starts = align(lp, phrase * reps)[:: len(phrase)] * len(audio) / len(lp) / SR
        gaps = np.diff(starts)
        print(f"{name}: {len(audio) / SR:.1f}s, repetition {gaps.min():.2f}-{gaps.max():.2f}s, median {np.median(gaps):.2f}s")
        print("   ", " ".join(f"{s:.1f}" for s in starts))
        # A little before the first token: the model marks a word slightly after it begins.
        cuts = [max(0.0, s - 0.12) for s in starts] + [len(audio) / SR]
        half = reps // 2
        for i in range(half):
            for size in (1, 2, 4):
                if i % size == 0 and i + size <= half:
                    clip = audio[int(cuts[i] * SR) : int(cuts[i + size] * SR)]
                    path = OUT / f"{name}_{i:02d}_{size}.wav"
                    sf.write(str(path), clip, SR, subtype="PCM_16")
                    train.append({"audio": path.relative_to(PROJECT_ROOT).as_posix(), "text": " ".join([text] * size),
                                  "dhikr_key": key, "reps": size, "whisper": "whisper" in name})
        test = np.concatenate([audio[int(cuts[half] * SR) :], np.zeros(SR, np.float32)])
        sf.write(str(EVAL / f"half_{name}.wav"), test, SR, subtype="PCM_16")
        tests.append({"file": f"half_{name}.wav", "suite": suite.replace("real", "half"),
                      "events": [{"key": key, "end": None}] * (reps - half), "seconds": round(len(test) / SR, 2)})
    with open(OUT / "manifest.jsonl", "w", encoding="utf-8") as f:
        f.writelines(json.dumps(r, ensure_ascii=False) + "\n" for r in train)
    manifest = EVAL / "manifest.jsonl"
    rows = [json.loads(l) for l in open(manifest, encoding="utf-8")]
    ours = {t["file"] for t in tests}
    rows = [r for r in rows if r["file"] not in ours] + tests
    with open(manifest, "w", encoding="utf-8") as f:
        f.writelines(json.dumps(r, ensure_ascii=False) + "\n" for r in rows)
    print(f"{len(train)} training clips, {len(tests)} test clips (whole recordings and held-out halves)")


if __name__ == "__main__":
    main()
