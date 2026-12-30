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

import hashlib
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
        "000f6e8c32a3f4907db664dd69f4b89b7f28f417de99f0556628e1a676a62e44",
    ),
    (
        "https://huggingface.co/mah92/sherpa-onnx-nemo-ctc-ar-fastconformer-hybrid-large-pcd-v1.0-non-streaming-int8-2024-12-25/resolve/main/tokens.txt",
        MODELS_DIR / "fastconformer-ar" / "tokens.txt",
        "9b938381a19a69bb279cdcfc299419f25a049ea1de192e0d10317274a0f20074",
    ),
    (
        "https://huggingface.co/mujoosmanovic/redimnet2-b3-onnx/resolve/main/redimnet2_b3_vb2_vox2_cnc2_ptn.onnx",
        MODELS_DIR / "speaker" / "redimnet2_b3.onnx",
        "4c72bed04eca4dfc9ee5f1b35949f57e902bb48f37d40b7bb7c62a7e491a07b0",
    ),
    (
        "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/ten-vad.onnx",
        MODELS_DIR / "vad" / "ten-vad.onnx",
        "718cb7eef47e3cf5ddbe7e967a7503f46b8b469c0706872f494dfa921b486206",
    ),
    (
        "https://github.com/k2-fsa/sherpa-onnx/releases/download/speech-enhancement-models/gtcrn_simple.onnx",
        MODELS_DIR / "denoiser" / "gtcrn_simple.onnx",
        "e77603ac0c23dac3227dd2d7135b3a585cbee2679048aecfa886657d3ae1b534",
    ),
]

EXPECTED_SHERPA_DLL_SHA256 = {
    "onnxruntime.dll": "422d776ab0e3218260f7f628fcb84606aaa5c21116f720c8619a6da5e0b2e0f9",
    "onnxruntime_providers_shared.dll": "0190137dee4933261c065c5d030c3568a68c7aa43cad942b4726a07011738bc2",
    "sherpa-onnx-c-api.dll": "ea2b0a61d57160b737360d27431921c5b306beb42215684ffe4494c9aee07e72",
    "sherpa-onnx-cxx-api.dll": "6cc84c04c0976635d5aea698c866b3d076cfea86f4db7c79135e22986a4eff0f",
}

SHERPA_CPU_URL = (
    "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/"
    "sherpa-onnx-v2.0.4-win-x64-shared-MD-Release-no-tts-lib.tar.bz2"
)
SHERPA_CPU_DIR = MODELS_DIR / "sherpa-cpu"


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest().lower()


def verify_sha256(path: Path, expected: str | None) -> None:
    if not expected:
        return
    actual = sha256_file(path)
    if actual != expected.lower():
        raise RuntimeError(
            f"SHA-256 mismatch for {path.name}: expected {expected.lower()}, got {actual}"
        )


def safe_extract_tar(tf: tarfile.TarFile, dest: Path) -> None:
    dest_resolved = dest.resolve()
    if sys.version_info >= (3, 12):
        tf.extractall(dest_resolved, filter="data")
        return
    for member in tf.getmembers():
        member_path = (dest_resolved / member.name).resolve()
        if dest_resolved not in member_path.parents and member_path != dest_resolved:
            raise RuntimeError(f"Unsafe tar entry rejected: {member.name}")
        if member.issym() or member.islnk() or member.isdev():
            raise RuntimeError(f"Unsupported tar link/device rejected: {member.name}")
    tf.extractall(dest_resolved)


def download_file(url: str, dst: Path, expected_sha256: str | None = None) -> None:
    dst.parent.mkdir(parents=True, exist_ok=True)
    if dst.exists() and dst.stat().st_size > 1000:
        if expected_sha256:
            verify_sha256(dst, expected_sha256)
            print(f"[SKIP] {dst.relative_to(PROJECT_ROOT)} ({dst.stat().st_size / 1e6:.2f} MB, SHA-256 verified)")
        else:
            print(f"[SKIP] {dst.relative_to(PROJECT_ROOT)} ({dst.stat().st_size / 1e6:.2f} MB)")
        return
    tmp = dst.with_suffix(dst.suffix + ".part")
    print(f"[GET]  {url}")
    req = urllib.request.Request(url, headers={"User-Agent": "TasbeehPlus/3.0"})
    try:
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
        verify_sha256(tmp, expected_sha256)
        tmp.replace(dst)
    except Exception:
        tmp.unlink(missing_ok=True)
        raise


def verify_sherpa_dlls(lib_dir: Path) -> None:
    for name, expected in EXPECTED_SHERPA_DLL_SHA256.items():
        dll = lib_dir / name
        if not dll.exists():
            raise RuntimeError(f"Missing expected Sherpa-ONNX DLL: {dll}")
        verify_sha256(dll, expected)


def ensure_sherpa_cpu() -> None:
    lib_check = list(SHERPA_CPU_DIR.rglob("sherpa-onnx-c-api.dll"))
    if lib_check:
        verify_sherpa_dlls(lib_check[0].parent)
        print(f"[SKIP] Sherpa-ONNX CPU runtime already present and verified: {lib_check[0].parent}")
        return
    SHERPA_CPU_DIR.mkdir(parents=True, exist_ok=True)
    archive = SHERPA_CPU_DIR / "sherpa-onnx-cpu.tar.bz2"
    download_file(SHERPA_CPU_URL, archive)
    print("[EXTRACT] Extracting Sherpa-ONNX universal Win-x64 CPU runtime...")
    with tarfile.open(archive, "r:bz2") as tf:
        safe_extract_tar(tf, SHERPA_CPU_DIR)
    archive.unlink(missing_ok=True)
    found = list(SHERPA_CPU_DIR.rglob("sherpa-onnx-c-api.dll"))
    if not found:
        raise RuntimeError("Sherpa-ONNX archive extracted without sherpa-onnx-c-api.dll")
    verify_sherpa_dlls(found[0].parent)
    print(f"[OK] Extracted and verified -> {found[0].parent}")


def main() -> None:
    for url, dst, expected_sha256 in DOWNLOADS:
        download_file(url, dst, expected_sha256)

    # Also ensure active model.int8.onnx points to pretrained initially if not yet fine-tuned
    active_fc = MODELS_DIR / "fastconformer-ar" / "model.int8.onnx"
    pretrained_fc = MODELS_DIR / "fastconformer-ar" / "pretrained.int8.onnx"
    if not active_fc.exists() and pretrained_fc.exists():
        shutil.copy2(pretrained_fc, active_fc)
        print(f"[INIT] Copied pretrained FastConformer -> {active_fc.relative_to(PROJECT_ROOT)}")

    ensure_sherpa_cpu()
    print("[DONE] All universal CPU models ready and SHA-256 verified.")


if __name__ == "__main__":
    main()
