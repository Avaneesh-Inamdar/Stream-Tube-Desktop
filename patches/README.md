# Windows Legacy x64

Target: Windows 7 SP1, 8 and 8.1 x64. On Windows 7 install the Platform Update
(KB2670838) and make sure `D3DCompiler_47.dll` is available (KB4019990).
The bundled libmpv also needs the Universal CRT on Windows 7–8.1 (KB2999226
or a superseding update).
This is a separate portable build; it does not register a protocol handler or
offer upstream updates. It uses `%APPDATA%\StreamTube Legacy` by default.

## Build and launch

Build on a supported host with MSVC 2022, the Windows SDK and LLVM, or use the
`streamtube-windows-legacy-x64` artifact from an Actions run on `windows-legacy`.
The archive downloaded from Actions supplies the executable, not libmpv.

```powershell
rustup toolchain install nightly-2026-12-01 --profile minimal --component rust-src
$env:LIBCLANG_PATH = Join-Path $env:ProgramFiles 'LLVM\bin'
$env:BINDGEN_EXTRA_CLANG_ARGS = '--target=x86_64-pc-windows-msvc'
cargo +nightly-2026-12-01 build --release --locked --target x86_64-win7-windows-msvc '-Zbuild-std=std,panic_abort,test' --features windows-legacy
.\tools\prepare-windows-legacy.ps1 -Executable .\target\x86_64-win7-windows-msvc\release\streamtube.exe
.\dist\windows-legacy-x64\streamtube.exe
```

The preparation script requires 7-Zip. It uses shinchiro's non-AVX x64 build
`mpv-dev-x86_64-20230917-git-181eddc.7z` and checks its SHA-256 before extraction.
Pass `-LibmpvArchive` to use an already downloaded copy. The DLL loads and
creates a software render context on Windows Embedded 8.1 x64; Windows 7 SP1
playback still needs a native test. This is an old video engine: avoid opening
untrusted media. The stock Windows 10/11 `libmpv-2.dll` is not interchangeable.

The legacy profile defaults to 480p with H.264 preferred. It starts with
ambient effects, hover previews and Shorts preloading off; these settings can
still be changed by the user. This lowers the expected workload, not a measured
end-to-end performance gain.

## Patch provenance

Apply numbered `.patch` files in order to upstream commit
`59fad98695499f17f79081d7250c6b6a15431f63` using `git apply`.
The changes are already applied on the `windows-legacy` branch.

- The vendored GPUI backend is based on `Polaris-cn10086/gpui-pre-windows7`
  at `0cb12291a1cae9de88af8907b598f5315c751e8c` (Apache-2.0; attribution in
  `vendor/gpui-pre-windows/NOTICE`). Stream Tube's DirectWrite RTL fix and
  touch-pan event handling were retained.
- The hardware changes cover D3D feature level 10.0, Shader Model 4.0 and the
  2x driver-selected MSAA pattern for feature level 10.0.

## Checks

Use `git diff --check` and the test command in the legacy workflow. Test on a
real old-Windows machine as well: launch without compatibility extensions, open
a video, check sound and seeking, then resize the window during playback. A
green CI run alone does not verify these steps.