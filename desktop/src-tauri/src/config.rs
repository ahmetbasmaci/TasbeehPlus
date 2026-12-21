use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub project_root: PathBuf,
    pub database_path: PathBuf,
    pub vad_model: PathBuf,
    pub speaker_model: PathBuf,
    pub whisper_gpu_encoder: PathBuf,
    pub whisper_gpu_decoder: PathBuf,
    pub whisper_gpu_tokens: PathBuf,
    pub whisper_base_encoder: PathBuf,
    pub whisper_base_decoder: PathBuf,
    pub whisper_base_tokens: PathBuf,
    pub whisper_turbo_encoder: PathBuf,
    pub whisper_turbo_decoder: PathBuf,
    pub whisper_turbo_tokens: PathBuf,
    pub classifier_model: PathBuf,
    pub classifier_meta: PathBuf,
    pub mel_filters_bin: PathBuf,
    pub feedback_dir: PathBuf,
    pub cudart_bin_dir: PathBuf,
    pub cuda_lib_dir: PathBuf,
    pub sherpa_lib_dir: PathBuf,
}

impl AppPaths {
    pub fn discover() -> Self {
        let root = find_project_root();
        Self {
            database_path: root.join("data").join("tasbeehplus.db"),
            vad_model: root.join("models").join("vad").join("silero_vad.onnx"),
            speaker_model: root.join("models").join("speaker").join("speaker_campp.onnx"),
            whisper_gpu_encoder: root.join("models").join("whisper-gpu").join("whisper-encoder.int8.onnx"),
            whisper_gpu_decoder: root.join("models").join("whisper-gpu").join("whisper-decoder.int8.onnx"),
            whisper_gpu_tokens: root.join("models").join("whisper-gpu").join("whisper-tokens.txt"),
            whisper_base_encoder: root.join("models").join("whisper").join("whisper-encoder.int8.onnx"),
            whisper_base_decoder: root.join("models").join("whisper").join("whisper-decoder.int8.onnx"),
            whisper_base_tokens: root.join("models").join("whisper").join("whisper-tokens.txt"),
            whisper_turbo_encoder: root.join("models").join("whisper-turbo").join("turbo-encoder.int8.onnx"),
            whisper_turbo_decoder: root.join("models").join("whisper-turbo").join("turbo-decoder.int8.onnx"),
            whisper_turbo_tokens: root.join("models").join("whisper-turbo").join("turbo-tokens.txt"),
            classifier_model: root.join("models").join("classifier").join("dhikr_classifier.onnx"),
            classifier_meta: root.join("models").join("classifier").join("classifier_meta.json"),
            mel_filters_bin: root.join("models").join("classifier").join("mel_filters_80.bin"),
            feedback_dir: root.join("training").join("feedback"),
            cudart_bin_dir: root
                .join("models")
                .join("cuda12-runtime")
                .join("nvidia")
                .join("cuda_runtime")
                .join("bin"),
            sherpa_lib_dir: root
                .join("models")
                .join("sherpa-cuda12")
                .join("sherpa-onnx-v2.0.4-cuda-12.x-cudnn-9.x-onnxruntime1.28.2-win-x64-cuda")
                .join("lib"),
            cuda_lib_dir: root
                .join("training")
                .join(".venv")
                .join("Lib")
                .join("site-packages")
                .join("torch")
                .join("lib"),
            project_root: root,
        }
    }

    pub fn has_gpu_base_models(&self) -> bool {
        self.whisper_gpu_encoder.exists()
            && self.whisper_gpu_decoder.exists()
            && self.whisper_gpu_tokens.exists()
    }

    pub fn has_turbo_models(&self) -> bool {
        self.whisper_turbo_encoder.exists()
            && self.whisper_turbo_decoder.exists()
            && self.whisper_turbo_tokens.exists()
    }

    pub fn has_base_models(&self) -> bool {
        self.whisper_base_encoder.exists()
            && self.whisper_base_decoder.exists()
            && self.whisper_base_tokens.exists()
    }

    pub fn has_classifier_models(&self) -> bool {
        self.classifier_model.exists()
            && self.classifier_meta.exists()
            && self.mel_filters_bin.exists()
            && (self.whisper_gpu_encoder.exists() || self.whisper_base_encoder.exists())
    }
}

fn find_project_root() -> PathBuf {
    if let Ok(env_root) = std::env::var("TASBEEHPLUS_ROOT") {
        let candidate = PathBuf::from(env_root);
        if candidate.join("models").exists() {
            return candidate;
        }
    }

    let mut search_starts = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        search_starts.push(cwd);
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            search_starts.push(parent.to_path_buf());
        }
    }

    for start in search_starts {
        let mut cur: Option<&Path> = Some(start.as_path());
        while let Some(dir) = cur {
            if dir.join("models").exists() && dir.join("data").exists() {
                return dir.to_path_buf();
            }
            if dir.join("models").exists() && dir.join("training").exists() {
                return dir.to_path_buf();
            }
            cur = dir.parent();
        }
    }

    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}
