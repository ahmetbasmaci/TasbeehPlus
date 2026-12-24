use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let project_root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .expect("Failed to locate workspace root");

    // Universal Windows x64 CPU Sherpa-ONNX v2.0.4 runtime (zero CUDA dependency — works on ANY PC!)
    let sherpa_cpu_lib_dir = project_root
        .join("models")
        .join("sherpa-cpu")
        .join("sherpa-onnx-v2.0.4-win-x64-shared-MD-Release-no-tts-lib")
        .join("lib");

    let sherpa_fallback_lib_dir = project_root
        .join("models")
        .join("sherpa-cuda12")
        .join("sherpa-onnx-v2.0.4-cuda-12.x-cudnn-9.x-onnxruntime1.28.2-win-x64-cuda")
        .join("lib");

    let sherpa_lib_dir = if sherpa_cpu_lib_dir.join("sherpa-onnx-c-api.lib").exists() {
        sherpa_cpu_lib_dir
    } else {
        sherpa_fallback_lib_dir
    };

    println!(
        "cargo:rustc-link-search=native={}",
        sherpa_lib_dir.display()
    );
    println!("cargo:rustc-link-lib=dylib=sherpa-onnx-c-api");
    println!("cargo:rerun-if-changed={}", sherpa_lib_dir.display());

    // Copy ONLY universal CPU runtime DLLs (~22 MB total) next to the compiled executable
    // AND into `deps/` so `cargo test` always loads ORT 1.28.2 before Windows System32's inbox ORT 1.17!
    if let Ok(out_dir) = env::var("OUT_DIR") {
        let out_path = PathBuf::from(out_dir);
        let profile = env::var("PROFILE").unwrap_or_else(|_| "debug".to_string());
        if let Some(profile_dir) = out_path.ancestors().find(|p| p.ends_with(&profile)) {
            let deps_dir = profile_dir.join("deps");
            let _ = fs::create_dir_all(&deps_dir);
            if let Ok(entries) = fs::read_dir(&sherpa_lib_dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.extension().and_then(|e| e.to_str()) == Some("dll") {
                        if let Some(name) = p.file_name() {
                            let _ = fs::copy(&p, profile_dir.join(name));
                            let _ = fs::copy(&p, deps_dir.join(name));
                            let _ = fs::copy(&p, out_path.join(name));
                        }
                    }
                }
            }
        }
    }

    tauri_build::build();
}
