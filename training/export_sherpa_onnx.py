"""
TasbeehPlus - Export fine-tuned OpenAI Whisper (.pt) to Sherpa-ONNX format
Generates:
  - models/whisper/whisper-encoder.int8.onnx
  - models/whisper/whisper-decoder.int8.onnx
  - models/whisper/whisper-tokens.txt
And verifies end-to-end offline Arabic transcription with sherpa_onnx.
"""

from __future__ import annotations

import inspect
import json
import os
import shutil
import sys
from pathlib import Path
from typing import Any

import sherpa_onnx
import soundfile as sf
import torch
import whisper
from onnxruntime.quantization import QuantType, quantize_dynamic
from whisper.model import disable_sdpa

# Import helper classes/functions from downloaded upstream sherpa-onnx script
TRAINING_DIR = Path(__file__).resolve().parent
PROJECT_ROOT = TRAINING_DIR.parent
sys.path.insert(0, str(TRAINING_DIR))
import sherpa_export_onnx_upstream as upstream  # noqa: E402


CONFIG_PATH = TRAINING_DIR / "config.json"


def load_config() -> dict[str, Any]:
    with open(CONFIG_PATH, "r", encoding="utf-8") as f:
        return json.load(f)


def onnx_export_compat(*args: Any, **kwargs: Any) -> Any:
    sig = inspect.signature(torch.onnx.export)
    if "dynamo" in sig.parameters:
        kwargs["dynamo"] = False
    return torch.onnx.export(*args, **kwargs)


@torch.no_grad()
def export_model() -> None:
    cfg = load_config()
    tcfg = cfg["training"]
    model_name = tcfg["output_model_name"]
    ckpt_path = PROJECT_ROOT / cfg["paths"]["checkpoints_dir"] / f"{model_name}.pt"
    out_dir = PROJECT_ROOT / cfg["paths"]["whisper_output_dir"]
    out_dir.mkdir(parents=True, exist_ok=True)

    if not ckpt_path.exists():
        raise FileNotFoundError(f"Fine-tuned checkpoint not found: {ckpt_path}")

    print(f"[EXPORT] Loading checkpoint on CPU: {ckpt_path}")
    model = whisper.load_model(str(ckpt_path), device="cpu")
    model.eval()

    prev_cwd = Path.cwd()
    os.chdir(str(out_dir))
    try:
        prefix = "whisper"
        upstream.convert_tokens(name=prefix, model=model)

        tokenizer = whisper.tokenizer.get_tokenizer(
            model.is_multilingual, num_languages=model.num_languages
        )

        audio = whisper.pad_or_trim(torch.rand(16000 * 2))
        n_mels = model.dims.n_mels
        mel = whisper.log_mel_spectrogram(audio, n_mels=n_mels).to(model.device).unsqueeze(0)

        encoder = upstream.AudioEncoderTensorCache(model.encoder, model.decoder)
        n_layer_cross_k, n_layer_cross_v = encoder(mel)

        encoder_fp32 = f"{prefix}-encoder.onnx"
        print(f"[EXPORT] Exporting encoder -> {encoder_fp32}")
        onnx_export_compat(
            encoder,
            mel,
            encoder_fp32,
            opset_version=17,
            input_names=["mel"],
            output_names=["n_layer_cross_k", "n_layer_cross_v"],
            dynamic_axes={
                "mel": {0: "n_audio", 2: "T"},
                "n_layer_cross_k": {1: "n_audio", 2: "T"},
                "n_layer_cross_v": {1: "n_audio", 2: "T"},
            },
        )

        encoder_meta_data = {
            "model_type": f"whisper-{tcfg['base_model']}",
            "version": "1",
            "maintainer": "tasbeehplus",
            "n_mels": model.dims.n_mels,
            "n_audio_ctx": model.dims.n_audio_ctx,
            "n_audio_state": model.dims.n_audio_state,
            "n_audio_head": model.dims.n_audio_head,
            "n_audio_layer": model.dims.n_audio_layer,
            "n_vocab": model.dims.n_vocab,
            "n_text_ctx": model.dims.n_text_ctx,
            "n_text_state": model.dims.n_text_state,
            "n_text_head": model.dims.n_text_head,
            "n_text_layer": model.dims.n_text_layer,
            "sot_sequence": ",".join(map(str, tokenizer.sot_sequence)),
            "all_language_tokens": ",".join(map(str, tokenizer.all_language_tokens)),
            "all_language_codes": ",".join(tokenizer.all_language_codes),
            "sot": tokenizer.sot,
            "sot_index": tokenizer.sot_sequence.index(tokenizer.sot),
            "eot": tokenizer.eot,
            "blank_id": tokenizer.encode(" ")[0],
            "is_multilingual": int(model.is_multilingual),
            "no_speech": tokenizer.no_speech,
            "non_speech_tokens": ",".join(map(str, tokenizer.non_speech_tokens)),
            "transcribe": tokenizer.transcribe,
            "translate": tokenizer.translate,
            "sot_prev": tokenizer.sot_prev,
            "sot_lm": tokenizer.sot_lm,
            "no_timestamps": tokenizer.no_timestamps,
        }
        upstream.add_meta_data(filename=encoder_fp32, meta_data=encoder_meta_data)

        n_audio = mel.shape[0]
        tokens = torch.tensor([[tokenizer.sot, tokenizer.sot, tokenizer.sot]] * n_audio)
        decoder = upstream.TextDecoderTensorCache(model.decoder, model.dims.n_text_ctx)
        n_layer_self_k_cache = torch.zeros(
            (len(model.decoder.blocks), n_audio, model.dims.n_text_ctx, model.dims.n_text_state)
        )
        n_layer_self_v_cache = torch.zeros(
            (len(model.decoder.blocks), n_audio, model.dims.n_text_ctx, model.dims.n_text_state)
        )
        offset = torch.zeros(1, dtype=torch.int64)
        _, n_layer_self_k_cache, n_layer_self_v_cache = decoder(
            tokens, n_layer_self_k_cache, n_layer_self_v_cache, n_layer_cross_k, n_layer_cross_v, offset
        )

        offset = torch.tensor([tokens.shape[1]], dtype=torch.int64)
        tokens = torch.tensor([[tokenizer.sot]] * n_audio)

        decoder_fp32 = f"{prefix}-decoder.onnx"
        print(f"[EXPORT] Exporting decoder -> {decoder_fp32}")
        onnx_export_compat(
            decoder,
            (tokens, n_layer_self_k_cache, n_layer_self_v_cache, n_layer_cross_k, n_layer_cross_v, offset),
            decoder_fp32,
            opset_version=17,
            input_names=[
                "tokens",
                "in_n_layer_self_k_cache",
                "in_n_layer_self_v_cache",
                "n_layer_cross_k",
                "n_layer_cross_v",
                "offset",
            ],
            output_names=["logits", "out_n_layer_self_k_cache", "out_n_layer_self_v_cache"],
            dynamic_axes={
                "tokens": {0: "n_audio", 1: "n_tokens"},
                "in_n_layer_self_k_cache": {1: "n_audio"},
                "in_n_layer_self_v_cache": {1: "n_audio"},
                "n_layer_cross_k": {1: "n_audio", 2: "T"},
                "n_layer_cross_v": {1: "n_audio", 2: "T"},
            },
        )

        encoder_int8 = f"{prefix}-encoder.int8.onnx"
        decoder_int8 = f"{prefix}-decoder.int8.onnx"
        if tcfg.get("quantize_int8", True):
            print("[EXPORT] Quantizing encoder & decoder to INT8...")
            quantize_dynamic(
                model_input=encoder_fp32,
                model_output=encoder_int8,
                op_types_to_quantize=["MatMul"],
                weight_type=QuantType.QInt8,
            )
            quantize_dynamic(
                model_input=decoder_fp32,
                model_output=decoder_int8,
                op_types_to_quantize=["MatMul"],
                weight_type=QuantType.QInt8,
            )
            # Remove large FP32 intermediates to keep models/ lean
            Path(encoder_fp32).unlink(missing_ok=True)
            Path(decoder_fp32).unlink(missing_ok=True)
        else:
            shutil.move(encoder_fp32, encoder_int8)
            shutil.move(decoder_fp32, decoder_int8)

        print("[VERIFY] Testing exported INT8 ONNX model with sherpa-onnx OfflineRecognizer...")
        recognizer = sherpa_onnx.OfflineRecognizer.from_whisper(
            encoder=str(out_dir / encoder_int8),
            decoder=str(out_dir / decoder_int8),
            tokens=str(out_dir / f"{prefix}-tokens.txt"),
            language=cfg["dataset"]["language"],
            task="transcribe",
            num_threads=4,
        )

        val_path = PROJECT_ROOT / cfg["paths"]["segments_dir"] / "val.jsonl"
        if val_path.exists():
            with open(val_path, "r", encoding="utf-8") as f:
                val_rows = [json.loads(line) for line in f if line.strip()]
            for row in val_rows[:5]:
                samples, sr = sf.read(str(PROJECT_ROOT / row["audio"]), dtype="float32")
                stream = recognizer.create_stream()
                stream.accept_waveform(sr, samples)
                recognizer.decode_stream(stream)
                print(f"  [ONNX TEST] Expected : {row['text']}")
                print(f"  [ONNX TEST] Predicted: {stream.result.text.strip()}")

        enc_mb = (out_dir / encoder_int8).stat().st_size / (1024 * 1024)
        dec_mb = (out_dir / decoder_int8).stat().st_size / (1024 * 1024)
        print(f"[DONE] Exported Sherpa-ONNX Whisper INT8 models ({enc_mb:.1f} MB + {dec_mb:.1f} MB) -> {out_dir}")
    finally:
        os.chdir(str(prev_cwd))


if __name__ == "__main__":
    torch.set_num_threads(1)
    torch.set_num_interop_threads(1)
    with disable_sdpa():
        export_model()
