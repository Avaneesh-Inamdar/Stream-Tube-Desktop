#![allow(clippy::disallowed_methods, reason = "build scripts are exempt")]

fn main() {
    // WIN7: HLSL is embedded in the binary and compiled at runtime with
    // `D3DCompile` (see `src/directx_renderer.rs`), so no `fxc.exe`/Windows SDK
    // is required at build time and cross-compiling from macOS/Linux works.
    for file in ["src/shaders.hlsl", "src/alpha_correction.hlsl", "build.rs"] {
        println!("cargo:rerun-if-changed={file}");
    }
}
