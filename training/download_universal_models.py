"""
Downloads all universal, cross-device (CPU-first, zero-CUDA) ONNX models
and Sherpa-ONNX Windows x64 shared runtime for TasbeehPlus v3.0:
  1. Sherpa-ONNX v2.0.4 Win-x64 Shared CPU Runtime (~18 MB, works on ANY Windows PC)
  2. NVIDIA Arabic FastConformer-Hybrid CTC INT8 ONNX (~174 MB, ~8.4% Arabic WER)
  3. ReDimNet2-B3 Multilingual Speaker Verification ONNX (VoxBlink2+VoxCeleb2+CNCeleb2)
  4. TEN-VAD ONNX (~332 KB, ultra-low-latency speech boundary detector)
  5. GTCRN Speech Enhancement ONNX (~535 KB, real-time noise & Bluetooth HFP denoiser)
"""

from __future__ import annotations

import shutil
import sys
import tarfile
import urllib.request
from pathlib import Path

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")

PROJECT_ROOT = Path(__file__).resolve().parent.parent
MODELS_DIR = PROJECT_ROOT / "models"

DOWNLOADS = [
    (
        "https://huggingface.co/mah92/sherpa-onnx-nemo-ctc-ar-fastconformer-hybrid-large-pcd-v1.0-non-streaming-int8-2024-12-25/resolve/main/model.int8.onnx",
        MODELS_DIR / "fastconformer-ar" / "pretrained.int8.onnx",
    ),
    (
        "https://huggingface.co/mah92/sherpa-onnx-nemo-ctc-ar-fastconformer-hybrid-large-pcd-v1.0-non-streaming-int8-2024-12-25/resolve/main/tokens.txt",
        MODELS_DIR / "fastconformer-ar" / "tokens.txt",
    ),
    (
        "https://huggingface.co/mujoosmanovic/redimnet2-b3-onnx/resolve/main/redimnet2_b3_vb2_vox2_cnc2_ptn.onnx",
        MODELS_DIR / "speaker" / "redimnet2_b3.onnx",
    ),
    (
        "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/ten-vad.onnx",
        MODELS_DIR / "vad" / "ten-vad.onnx",
    ),
    (
        "https://github.com/k2-fsa/sherpa-onnx/releases/download/speech-enhancement-models/gtcrn_simple.onnx",
        MODELS_DIR / "denoiser" / "gtcrn_simple.onnx",
    ),
]

SHERPA_CPU_URL = (
    "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/"
    "sherpa-onnx-v2.0.4-win-x64-shared-MD-Release-no-tts-lib.tar.bz2"
)
SHERPA_CPU_DIR = MODELS_DIR / "sherpa-cpu"


def download_file(url: str, dst: Path) -> None:
    dst.parent.mkdir(parents=True, exist_ok=True)
    if dst.exists() and dst.stat().st_size > 1000:
        print(f"[SKIP] {dst.relative_to(PROJECT_ROOT)} ({dst.stat().st_size / 1e6:.2f} MB)")
        return
    tmp = dst.with_suffix(dst.suffix + ".part")
    print(f"[GET]  {url}")
    req = urllib.request.Request(url, headers={"User-Agent": "TasbeehPlus/3.0"})
    with urllib.request.urlopen(req, timeout=120) as resp, open(tmp, "wb") as out:
        total = int(resp.headers.get("Content-Length") or 0)
        done = 0
        while True:
            chunk = resp.read(1024 * 256)
            if not chunk:
                break
            out.write(chunk)
            done += len(chunk)
        print(f"[OK]   {dst.relative_to(PROJECT_ROOT)} ({done / 1e6:.2f} MB / {total / 1e6:.2f} MB)")
    tmp.replace(dst)


def ensure_sherpa_cpu() -> None:
    lib_check = list(SHERPA_CPU_DIR.rglob("sherpa-onnx-c-api.dll"))
    if lib_check:
        print(f"[SKIP] Sherpa-ONNX CPU runtime already present: {lib_check[0].parent}")
        return
    SHERPA_CPU_DIR.mkdir(parents=True, exist_ok=True)
    archive = SHERPA_CPU_DIR / "sherpa-onnx-cpu.tar.bz2"
    download_file(SHERPA_CPU_URL, archive)
    print("[EXTRACT] Extracting Sherpa-ONNX universal Win-x64 CPU runtime...")
    with tarfile.open(archive, "r:bz2") as tf:
        tf.extractall(SHERPA_CPU_DIR)
    archive.unlink(missing_ok=True)
    found = list(SHERPA_CPU_DIR.rglob("sherpa-onnx-c-api.dll"))
    print(f"[OK] Extracted -> {found[0].parent if found else 'NOT FOUND'}")


def main() -> None:
    for url, dst in DOWNLOADS:
        download_file(url, dst)

    # Also ensure active model.int8.onnx points to pretrained initially if not yet fine-tuned
    active_fc = MODELS_DIR / "fastconformer-ar" / "model.int8.onnx"
    pretrained_fc = MODELS_DIR / "fastconformer-ar" / "pretrained.int8.onnx"
    if not active_fc.exists() and pretrained_fc.exists():
        shutil.copy2(pretrained_fc, active_fc)
        print(f"[INIT] Copied pretrained FastConformer -> {active_fc.relative_to(PROJECT_ROOT)}")

    ensure_sherpa_cpu()
    print("[DONE] All universal CPU models ready.")


if __name__ == "__main__":
    main()
