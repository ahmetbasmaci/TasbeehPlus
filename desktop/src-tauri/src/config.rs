use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub project_root: PathBuf,
    pub database_path: PathBuf,
    pub logs_dir: PathBuf,
    pub ten_vad_model: PathBuf,
    pub vad_model: PathBuf,
    pub gtcrn_model: PathBuf,
    pub fastconformer_model: PathBuf,
    pub fastconformer_tokens: PathBuf,
    pub fastconformer_mel_bin: PathBuf,
    pub redimnet_model: PathBuf,
    pub imposter_cohort_bin: PathBuf,
    pub speaker_model: PathBuf,
    pub whisper_turbo_encoder: PathBuf,
    pub whisper_turbo_decoder: PathBuf,
    pub whisper_turbo_tokens: PathBuf,
    pub whisper_base_encoder: PathBuf,
    pub whisper_base_decoder: PathBuf,
    pub whisper_base_tokens: PathBuf,
    pub feedback_dir: PathBuf,
    pub sherpa_lib_dir: PathBuf,
}

impl AppPaths {
    pub fn discover() -> Self {
        let root = find_project_root();
        let data_dir = resolve_data_dir(&root);
        let logs_dir = if data_dir == root.join("data") {
            data_dir.join("logs")
        } else {
            data_dir.parent().unwrap_or(&data_dir).join("logs")
        };

        let sherpa_cpu = root
            .join("models")
            .join("sherpa-cpu")
            .join("sherpa-onnx-v2.0.4-win-x64-shared-MD-Release-no-tts-lib")
            .join("lib");
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| root.clone());
        let sherpa_lib_dir = if sherpa_cpu.join("onnxruntime.dll").exists() {
            sherpa_cpu
        } else {
            exe_dir
        };

        Self {
            database_path: data_dir.join("tasbeehplus.db"),
            logs_dir,
            ten_vad_model: root.join("models").join("vad").join("ten-vad.onnx"),
            vad_model: root.join("models").join("vad").join("silero_vad.onnx"),
            gtcrn_model: root.join("models").join("denoiser").join("gtcrn_simple.onnx"),
            fastconformer_model: root
                .join("models")
                .join("fastconformer-ar")
                .join("model.int8.onnx"),
            fastconformer_tokens: root
                .join("models")
                .join("fastconformer-ar")
                .join("tokens.txt"),
            fastconformer_mel_bin: root
                .join("models")
                .join("fastconformer-ar")
                .join("fbank_mel_80.bin"),
            redimnet_model: root.join("models").join("speaker").join("redimnet2_b3.onnx"),
            imposter_cohort_bin: root
                .join("models")
                .join("speaker")
                .join("imposter_cohort.bin"),
            speaker_model: root.join("models").join("speaker").join("speaker_campp.onnx"),
            whisper_turbo_encoder: root
                .join("models")
                .join("whisper-turbo")
                .join("turbo-encoder.int8.onnx"),
            whisper_turbo_decoder: root
                .join("models")
                .join("whisper-turbo")
                .join("turbo-decoder.int8.onnx"),
            whisper_turbo_tokens: root
                .join("models")
                .join("whisper-turbo")
                .join("turbo-tokens.txt"),
            whisper_base_encoder: root
                .join("models")
                .join("whisper")
                .join("whisper-encoder.int8.onnx"),
            whisper_base_decoder: root
                .join("models")
                .join("whisper")
                .join("whisper-decoder.int8.onnx"),
            whisper_base_tokens: root
                .join("models")
                .join("whisper")
                .join("whisper-tokens.txt"),
            feedback_dir: root.join("training").join("feedback"),
            sherpa_lib_dir,
            project_root: root,
        }
    }

    pub fn has_fastconformer_models(&self) -> bool {
        self.fastconformer_model.exists()
            && self.fastconformer_tokens.exists()
            && self.fastconformer_mel_bin.exists()
    }

    pub fn has_redimnet_model(&self) -> bool {
        self.redimnet_model.exists()
    }

    pub fn has_turbo_whisper_models(&self) -> bool {
        self.whisper_turbo_encoder.exists()
            && self.whisper_turbo_decoder.exists()
            && self.whisper_turbo_tokens.exists()
    }

    pub fn has_base_whisper_models(&self) -> bool {
        self.whisper_base_encoder.exists()
            && self.whisper_base_decoder.exists()
            && self.whisper_base_tokens.exists()
    }
}

/// The setup file puts its uninstaller beside the app. A copy run from the project folder has none.
pub fn is_installed_copy() -> bool {
    std::env::current_exe().is_ok_and(|exe| exe.with_file_name("uninstall.exe").exists())
}

fn resolve_data_dir(root: &Path) -> PathBuf {
    let local_data = root.join("data");
    if local_data.exists() || root.join("training").exists() {
        return local_data;
    }
    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local_app).join("TasbeehPlus").join("data");
    }
    local_data
}

fn find_project_root() -> PathBuf {
    if let Ok(env_root) = std::env::var("TASBEEHPLUS_ROOT") {
        let candidate = PathBuf::from(env_root);
        if candidate.join("models").exists() {
            return candidate;
        }
    }

    // 1. Portable / Installed exe directory (for any end-user Windows PC!)
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            if parent.join("models").exists() {
                return parent.to_path_buf();
            }
        }
    }

    // 2. Standard per-user %LOCALAPPDATA%\TasbeehPlus directory
    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        let app_dir = PathBuf::from(local_app).join("TasbeehPlus");
        if app_dir.join("models").exists() {
            return app_dir;
        }
    }

    // 3. Development workspace ancestor discovery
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
            if dir.join("models").exists() && (dir.join("data").exists() || dir.join("training").exists()) {
                return dir.to_path_buf();
            }
            cur = dir.parent();
        }
    }

    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}
