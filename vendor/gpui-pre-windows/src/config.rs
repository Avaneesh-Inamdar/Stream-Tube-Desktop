//! Public runtime configuration for the Windows 7 backend.
//!
//! These setters take effect before the platform (and its Direct3D devices /
//! text system) is constructed. They are used by `gpui-pre-windows7` so callers
//! can choose the compatibility mode without mutating process environment
//! variables. Environment variables remain the fallback:
//!
//! * `GPUI_WIN7_COMPAT=1` forces the Windows 7 rendering/text paths.
//! * `GPUI_FORCE_WARP=1` forces the WARP software rasterizer.

/// Override automatic OS detection. `None` restores automatic detection.
pub fn set_legacy_override(value: Option<bool>) {
    crate::compat::set_legacy_override(value);
}

/// Whether the Windows 7 compatibility paths are active.
pub fn legacy_mode() -> bool {
    crate::compat::legacy_mode()
}

/// Force the WARP software rasterizer (or clear the override).
pub fn set_force_warp(value: bool) {
    crate::compat::set_force_warp(value);
}

/// Whether software rendering has been requested.
pub fn force_warp() -> bool {
    crate::compat::force_warp_env()
}

/// The real Windows version reported by `RtlGetVersion` (not the compatibility
/// shim used by `GetVersionEx`). Returns `(0, 0, 0)` if the call fails.
pub fn windows_version() -> (u32, u32, u32) {
    crate::compat::windows_version()
}
