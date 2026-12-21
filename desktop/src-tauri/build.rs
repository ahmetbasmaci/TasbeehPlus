use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let project_root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .expect("Failed to locate workspace root");

    let sherpa_lib_dir = project_root
        .join("models")
        .join("sherpa-cuda12")
        .join("sherpa-onnx-v2.0.4-cuda-12.x-cudnn-9.x-onnxruntime1.28.2-win-x64-cuda")
        .join("lib");

    let cudart_bin_dir = project_root
        .join("models")
        .join("cuda12-runtime")
        .join("nvidia")
        .join("cuda_runtime")
        .join("bin");

    println!(
        "cargo:rustc-link-search=native={}",
        sherpa_lib_dir.display()
    );
    println!("cargo:rustc-link-lib=dylib=sherpa-onnx-c-api");
    println!("cargo:rerun-if-changed={}", sherpa_lib_dir.display());

    // Copy runtime Sherpa-ONNX + CUDA 12 DLLs into target/<profile>
    if let Ok(out_dir) = env::var("OUT_DIR") {
        let out_path = PathBuf::from(out_dir);
        let profile = env::var("PROFILE").unwrap_or_else(|_| "debug".to_string());
        if let Some(profile_dir) = out_path.ancestors().find(|p| p.ends_with(&profile)) {
            if let Ok(entries) = fs::read_dir(&sherpa_lib_dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.extension().and_then(|e| e.to_str()) == Some("dll") {
                        if let Some(name) = p.file_name() {
                            let _ = fs::copy(&p, profile_dir.join(name));
                        }
                    }
                }
            }
            let cudart = cudart_bin_dir.join("cudart64_12.dll");
            if cudart.exists() {
                let _ = fs::copy(&cudart, profile_dir.join("cudart64_12.dll"));
            }
        }
    }

    tauri_build::build();
}
