use std::path::Path;
use std::{env, fs};

/// The speech library ships as separate files, because it and llama.cpp each contain
/// their own version of ggml and would clash inside one binary.
const MAC_LIBRARIES: [&str; 4] = [
    "libtranscribe.0.6.dylib",
    "libggml.1.dylib",
    "libggml-base.1.dylib",
    "libggml-cpu.1.dylib",
];
/// Apple Silicon only.
const METAL_LIBRARY: &str = "libggml-metal.1.dylib";

fn main() {
    let system = env::var("CARGO_CFG_TARGET_OS").unwrap();
    let libraries = env::var("DEP_TRANSCRIBE_CPP_LIB_DIR").expect("transcribe-cpp was not built");
    let libraries = Path::new(&libraries);
    let frameworks = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("frameworks");
    fs::create_dir_all(&frameworks).unwrap();

    match system.as_str() {
        "macos" => {
            for library in MAC_LIBRARIES {
                fs::copy(libraries.join(library), frameworks.join(library)).unwrap();
            }
            if env::var("CARGO_CFG_TARGET_ARCH").unwrap() == "aarch64" {
                fs::copy(libraries.join(METAL_LIBRARY), frameworks.join(METAL_LIBRARY)).unwrap();
            }
            println!("cargo:rustc-link-arg-bin=tazyy=-Wl,-rpath,@executable_path/../Frameworks");
        }
        "windows" => copy_all(&libraries.parent().unwrap().join("bin"), &frameworks, ".dll"),
        _ => {
            copy_all(libraries, &frameworks, ".so");
            println!("cargo:rustc-link-arg-bin=tazyy=-Wl,-rpath,$ORIGIN/lib");
            // Keeps llama.cpp's ggml private, or the speech library would call into it.
            println!("cargo:rustc-link-arg=-Wl,--exclude-libs,ALL");
        }
    }
    if system != "windows" && env::var_os("TAZYY_PACKAGE").is_none() {
        println!("cargo:rustc-link-arg=-Wl,-rpath,{}", frameworks.display());
    }
    println!("cargo:rerun-if-env-changed=TAZYY_PACKAGE");
    tauri_build::build()
}

fn copy_all(from: &Path, to: &Path, kind: &str) {
    for file in fs::read_dir(from).unwrap().flatten() {
        let name = file.file_name().into_string().unwrap();
        if name.contains(kind) {
            fs::copy(file.path(), to.join(name)).unwrap();
        }
    }
}
