# Windows Legacy x64

Target: Windows 7 SP1, 8 and 8.1 x64. On Windows 7 install the Platform Update
(KB2670838) and make sure `D3DCompiler_47.dll` is available (KB4019990).
The bundled libmpv also needs the Universal CRT on Windows 7–8.1 (KB2999226
or a superseding update).
This is a separate legacy build; it does not register a protocol handler or
offer upstream updates. It uses `%APPDATA%\StreamTube Legacy` by default.

## Build and launch

Build on a supported host with MSVC 2022, the Windows SDK and LLVM, or use the
`streamtube-windows-legacy-x64` artifact from an Actions run on `windows-legacy`.
The Actions archive supplies the executable and the online installer, not libmpv.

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

## Build the installer

After preparing `dist\windows-legacy-x64` as above, use Inno Setup 6.7.4:

```powershell
ISCC.exe /DAppVersion=1.0.4 installer\streamtube-legacy.iss
```

The result is `dist\StreamTube-1.0.4-windows-legacy-x64-setup.exe`. It bundles
the executable and pinned libmpv, installs per user into
`%LOCALAPPDATA%\Programs\Stream Tube Legacy`, and offers an optional desktop
shortcut. It leaves the legacy profile in `%APPDATA%` on uninstall. Windows
prerequisites listed above are not included.

For an installer that does not redistribute libmpv, pass `/DFetchMpv=1` to
the same command. The resulting `*-online-setup.exe` needs only `streamtube.exe`
under `dist\windows-legacy-x64` at build time. At install time it downloads the pinned archive
from the [upstream binary provider](https://sourceforge.net/projects/mpv-player-windows/files/libmpv/),
or takes that same `.7z` from beside Setup. Both paths verify its SHA-256
before extraction. The archive beside Setup is useful if an old Windows
installation cannot connect to the download mirror.

## Patch provenance

Apply numbered `.patch` files in order to upstream commit
`59fad98695499f17f79081d7250c6b6a15431f63` using `git apply`.
The changes are already applied on the `windows-legacy` branch.

- The vendored GPUI backend is based on `Polaris-cn10086/gpui-pre-windows7`
  at `0cb12291a1cae9de88af8907b598f5315c751e8c` (Apache-2.0; attribution in
  `vendor/gpui-pre-windows/NOTICE`). Stream Tube's modern DirectWrite RTL fix
  and touch-pan event handling were retained; RTL on the legacy DirectWrite
  path still needs separate validation.
- The hardware changes cover D3D feature level 10.0, Shader Model 4.0 and the
  2x driver-selected MSAA pattern for feature level 10.0.

## Checks

Use `git diff --check` and the test command in the legacy workflow. Test on a
real old-Windows machine as well: launch without compatibility extensions, open
a video, check sound and seeking, then resize the window during playback. A
green CI run alone does not verify these steps.

On Windows Embedded 8.1 Industry Enterprise x64, the `6b9246a` CI executable
with the pinned libmpv passed native launch without VxKex and streamed 480p
H.264/AAC at about 25 fps with WASAPI. Audio output, seeking and resizing were
checked on the same machine during legacy-branch testing. Native tests on
Windows 7 SP1 and Windows 8 are still pending.

On Windows Embedded 8.1, one first playback stayed at `0:00` while the
pinned libmpv waited about 24 seconds inside WASAPI initialization. The legacy
player now tries SDL with DirectSound first and falls back to WASAPI if SDL
cannot open audio, for example when another independent playback tab is already
using SDL. This does not change system audio settings or the standard build.
For diagnostics, set `STREAMTUBE_MPV_LOG` to a writable file path before launch
and look for `AO: [sdl]` or `AO: [wasapi]`. Redact stream URLs before sharing
the log.

The legacy player uses software video decoding when the primary DXGI adapter
is an NVIDIA Quadro NVS 150M (`10de:06ea`). On the Windows Embedded 8.1 test
PC, the same local H.264 1080p60 sample produced about 12 rendered fps with
D3D11 copy-back, 22 fps with DXVA2 copy-back, and 57 fps with software decoding.
This does not cap stream quality, change GPU drawing, or change the hardware
decoding preference for other adapters or standard builds. To check the actual
decoder, look for `Using hardware decoding` or `Using software decoding` in
the mpv log while the video is running.

On that adapter only, the Legacy player selects H.264 for embedded video and
does not fall back to VP9, AV1 or other video codecs. The quality menu lists
H.264 variants; some videos or resolutions may not offer one. Other adapters
and standard builds keep their codec preferences.

A second native comparison used the same local H.264 1080p60 clip for each
mode, the pinned libmpv software render API at 960x540, and null audio. Across
roughly 20 seconds of media time, software decoding dropped 104 output frames
vs. 989 with `dxva2-copy`. Requesting `dxva2` (native) fell back to software in
that render API. Standalone Direct3D 9 output worked with software decoding,
but `dxva2-copy` there also failed to keep up. Vulkan initialization returned
`VK_ERROR_INCOMPATIBLE_DRIVER`; the pinned libmpv has no Direct3D 7 output.

Legacy restored windows draw their own content to the edges instead of showing
the light Windows resize frame. The edges and corners remain resize handles;
maximized windows retain the system work-area insets.