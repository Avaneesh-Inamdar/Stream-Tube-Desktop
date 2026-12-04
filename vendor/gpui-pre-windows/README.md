# gpui-windows-win7

Windows 7 SP1 x64 port of Zed's `gpui_windows` backend, packaged as a normal path
dependency for `gpui-pre-windows7`.

## Provenance

* Upstream: `gpui-pre-windows` 0.3.12 (the crates.io snapshot of
  `zed-industries/zed@d2a4fb6`'s `crates/gpui_windows`), Apache-2.0.
* Windows 7 base fork: <https://github.com/wuxign/gpui-pre-windows/tree/win7>
  (Apache-2.0).
* Earlier port workspace: `<earlier-port>` (`gpui_win7`), which rebased
  the 0.3.13 branch fixes back onto the 0.3.12 API required by gpui-kit 0.10.0.

The crate was renamed from `gpui-pre-windows` / `gpui_windows` to
`gpui-windows-win7` / `gpui_windows_win7` so it can coexist with the crates.io
package during the `cargo-win7` build without a `[patch]` entry for the backend.
It is intentionally not published.

## What is different from upstream

The full list lives in `patches/gpui-pre-windows-win7.patch`. The important
changes:

* **DXGI**: `CreateDXGIFactory1` / `IDXGIFactory1`, `IDXGISwapChain` bitblt
  swap chains on Windows 7, flip-model + DirectComposition on Windows 8+.
  `ResizeBuffers` uses the real buffer count. No static `dcomp.dll` import.
* **Direct3D**: Windows 7 feature levels 11_0/10_1, WARP software fallback;
  instance data uses typed `R32_UINT` buffers (`Buffer<uint>` in
  `legacy_buffers.hlsl`) instead of `StructuredBuffer`, so WARP at FL10.1 works.
  VirtualBox's D3D11 shim is detected and avoided by default
  (`GPUI_ALLOW_VIRTUALBOX_GPU=1` opts back in).
* **Text**: `LegacyDirectWriteTextSystem` (`legacy_direct_write.rs`,
  `legacy_fonts.rs`) implements the `PlatformTextSystem` trait using
  DirectWrite 1.0 APIs (Win7) with a manual font fallback chain and a custom
  in-memory font loader. Windows 8+ keeps the modern DirectWrite 3 backend.
  `text_system.rs` selects at runtime.
* **WinRT / Win8+ APIs**: no WinRT `UISettings` or toast imports; theme and
  scrollbar settings come from the registry. `GetDpiForWindow`,
  `GetSystemMetricsForDpi`, `GetDpiForMonitor`, `DCompositionCreateDevice`,
  `DXGIGetDebugInterface1`, `GetPointerType`,
  `RegisterSuspendResumeNotification`, `GetCurrentPackageFullName`,
  `RoGetActivationFactory` and friends are resolved with
  `GetProcAddress` (see `compat.rs`) and have Windows 7 fallbacks.
* **COM/ICU**: `combase.dll` import slots are redirected to `ole32.dll`
  (`legacy_com_imports.rs`); ICU is not used.
* **Build**: HLSL is embedded in the binary and compiled at runtime through
  `D3DCompile` from `d3dcompiler_47.dll`; no `fxc.exe`/Windows SDK needed at
  build time. `build.rs` only declares rerun-if-changed inputs.

## Runtime configuration

`config.rs` exposes overrides used by `gpui-pre-windows7`:

```rust
gpui_windows_win7::config::set_legacy_override(Some(true)); // force Win7 paths
gpui_windows_win7::config::set_force_warp(true);            // WARP only
```

Environment variables remain the default:

* `GPUI_WIN7_COMPAT=1` — force the Windows 7 paths on a newer Windows.
* `GPUI_FORCE_WARP=1` — force the WARP rasterizer.
* `GPUI_ALLOW_VIRTUALBOX_GPU=1` — do not auto-switch to WARP in VirtualBox.
* `GPUI_LOG=trace` — verbose logging.

## License

Apache-2.0. See `LICENSE-APACHE` and the repository `NOTICE`.
