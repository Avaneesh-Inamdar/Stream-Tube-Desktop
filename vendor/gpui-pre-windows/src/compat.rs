//! Resolve optional Windows APIs without importing absent DLLs at startup.
use std::{
    ffi::{CStr, c_void},
    sync::{
        OnceLock,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{DirectComposition::*, Dxgi::IDXGIDevice, Gdi::*},
        System::{LibraryLoader::*, Power::HPOWERNOTIFY, SystemInformation::GetSystemDirectoryW},
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    core::*,
};

/// `None` = automatic detection, `Some(true)` = force the Windows 7 path,
/// `Some(false)` = force the modern path. Set by `gpui-pre-windows7` before
/// the platform is constructed; environment/OS detection remains the default.
static LEGACY_OVERRIDE: AtomicU8 = AtomicU8::new(0);
const LEGACY_AUTO: u8 = 0;
const LEGACY_FORCE: u8 = 1;
const LEGACY_DISABLE: u8 = 2;

pub(crate) fn set_legacy_override(value: Option<bool>) {
    let encoded = match value {
        None => LEGACY_AUTO,
        Some(true) => LEGACY_FORCE,
        Some(false) => LEGACY_DISABLE,
    };
    LEGACY_OVERRIDE.store(encoded, Ordering::Release);
}

pub(crate) fn windows_version() -> (u32, u32, u32) {
    let mut version = windows::Win32::System::SystemInformation::OSVERSIONINFOW::default();
    version.dwOSVersionInfoSize = std::mem::size_of_val(&version) as u32;
    let status = unsafe { windows::Wdk::System::SystemServices::RtlGetVersion(&mut version) };
    if status.is_ok() {
        (
            version.dwMajorVersion,
            version.dwMinorVersion,
            version.dwBuildNumber,
        )
    } else {
        (0, 0, 0)
    }
}

pub(crate) fn legacy_mode() -> bool {
    match LEGACY_OVERRIDE.load(Ordering::Acquire) {
        LEGACY_FORCE => return true,
        LEGACY_DISABLE => return false,
        _ => {}
    }

    static LEGACY: OnceLock<bool> = OnceLock::new();
    *LEGACY.get_or_init(|| {
        if std::env::var("GPUI_WIN7_COMPAT").is_ok_and(|v| v == "1") {
            return true;
        }
        let (major, _, _) = windows_version();
        major < 10
    })
}

pub(crate) fn system_proc(
    library: &str,
    symbol: &CStr,
) -> Option<unsafe extern "system" fn() -> isize> {
    let mut path = [0u16; 32768];
    let len = unsafe { GetSystemDirectoryW(Some(&mut path)) } as usize;
    if len == 0 || len >= path.len() {
        return None;
    }
    let mut path = path[..len].to_vec();
    path.push(b'\\' as u16);
    path.extend(library.encode_utf16());
    path.push(0);
    // A successful module reference is kept alive for cached function pointers.
    let module = unsafe { LoadLibraryW(PCWSTR(path.as_ptr())) }.ok()?;
    let function = unsafe { GetProcAddress(module, PCSTR(symbol.as_ptr().cast())) };
    if function.is_none() {
        let _ = unsafe { windows::Win32::Foundation::FreeLibrary(module) };
    }
    function
}

fn system_dpi() -> u32 {
    unsafe {
        let dc = GetDC(None);
        if dc.is_invalid() {
            return 96;
        }
        let dpi = GetDeviceCaps(Some(dc), LOGPIXELSX);
        ReleaseDC(None, dc);
        if dpi > 0 { dpi as u32 } else { 96 }
    }
}

pub(crate) fn window_dpi(hwnd: HWND) -> u32 {
    type Function = unsafe extern "system" fn(HWND) -> u32;
    static FUNCTION: OnceLock<Option<Function>> = OnceLock::new();
    if !legacy_mode() {
        if let Some(function) = FUNCTION.get_or_init(|| {
            system_proc("user32.dll", c"GetDpiForWindow").map(|p| unsafe { std::mem::transmute(p) })
        }) {
            let dpi = unsafe { function(hwnd) };
            if dpi > 0 {
                return dpi;
            }
        }
    }
    system_dpi()
}

pub(crate) fn monitor_scale(monitor: HMONITOR) -> f32 {
    type Function =
        unsafe extern "system" fn(HMONITOR, MONITOR_DPI_TYPE, *mut u32, *mut u32) -> HRESULT;
    static FUNCTION: OnceLock<Option<Function>> = OnceLock::new();
    if !legacy_mode() {
        if let Some(function) = FUNCTION.get_or_init(|| {
            system_proc("shcore.dll", c"GetDpiForMonitor")
                .map(|p| unsafe { std::mem::transmute(p) })
        }) {
            let (mut x, mut y) = (0, 0);
            if unsafe { function(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y) }.is_ok() && x > 0 {
                return x as f32 / 96.;
            }
        }
    }
    system_dpi() as f32 / 96.
}

pub(crate) fn metrics_for_dpi(index: SYSTEM_METRICS_INDEX, dpi: u32) -> i32 {
    type Function = unsafe extern "system" fn(SYSTEM_METRICS_INDEX, u32) -> i32;
    static FUNCTION: OnceLock<Option<Function>> = OnceLock::new();
    if !legacy_mode() {
        if let Some(function) = FUNCTION.get_or_init(|| {
            system_proc("user32.dll", c"GetSystemMetricsForDpi")
                .map(|p| unsafe { std::mem::transmute(p) })
        }) {
            return unsafe { function(index, dpi) };
        }
    }
    // GetSystemMetrics is already expressed in system-DPI pixels on Win7.
    unsafe { GetSystemMetrics(index) }
}

pub(crate) fn composition_device(device: &IDXGIDevice) -> Result<IDCompositionDevice> {
    type Function =
        unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT;
    static FUNCTION: OnceLock<Option<Function>> = OnceLock::new();
    let function = FUNCTION
        .get_or_init(|| {
            system_proc("dcomp.dll", c"DCompositionCreateDevice")
                .map(|p| unsafe { std::mem::transmute(p) })
        })
        .ok_or_else(|| Error::from_hresult(E_NOINTERFACE))?;
    let mut result = std::ptr::null_mut();
    unsafe {
        function(device.as_raw(), &IDCompositionDevice::IID, &mut result).ok()?;
        IDCompositionDevice::from_abi(result)
    }
}

// ---------------------------------------------------------------------------
// Windows 8+ APIs with graceful degradation on Windows 7.
// ---------------------------------------------------------------------------

/// `RegisterSuspendResumeNotification` (user32, Windows 8+). On Windows 7 the
/// window still receives `WM_POWERBROADCAST`, so wake notifications keep working.
pub(crate) fn register_suspend_resume_notification(hwnd: HWND) -> Option<HPOWERNOTIFY> {
    type Function = unsafe extern "system" fn(HANDLE, u32) -> isize;
    static FUNCTION: OnceLock<Option<Function>> = OnceLock::new();
    let function = (*FUNCTION.get_or_init(|| {
        system_proc("user32.dll", c"RegisterSuspendResumeNotification")
            .map(|p| unsafe { std::mem::transmute(p) })
    }))?;
    // DEVICE_NOTIFY_WINDOW_HANDLE == 0
    let handle = unsafe { function(HANDLE(hwnd.0), 0) };
    if handle == 0 || handle == -1 {
        None
    } else {
        Some(HPOWERNOTIFY(handle))
    }
}

pub(crate) fn unregister_suspend_resume_notification(notification: HPOWERNOTIFY) {
    type Function = unsafe extern "system" fn(isize) -> BOOL;
    static FUNCTION: OnceLock<Option<Function>> = OnceLock::new();
    if let Some(function) = FUNCTION.get_or_init(|| {
        system_proc("user32.dll", c"UnregisterSuspendResumeNotification")
            .map(|p| unsafe { std::mem::transmute(p) })
    }) {
        let _ = unsafe { function(notification.0) };
    }
}

/// Whether the process has MSIX identity. Windows 7 never does.
pub(crate) fn has_package_identity() -> bool {
    type Function = unsafe extern "system" fn(*mut u32, *mut u16) -> u32;
    static FUNCTION: OnceLock<Option<Function>> = OnceLock::new();
    let Some(function) = FUNCTION.get_or_init(|| {
        system_proc("kernel32.dll", c"GetCurrentPackageFullName")
            .map(|p| unsafe { std::mem::transmute(p) })
    }) else {
        return false;
    };
    let mut length = 0u32;
    // ERROR_INSUFFICIENT_BUFFER means a package identity exists.
    unsafe { function(&mut length, std::ptr::null_mut()) == 122 }
}

/// `GetPointerType` (user32, Windows 8+, WM_POINTER). `None` on Windows 7.
pub(crate) fn pointer_type(pointer_id: u32) -> Option<POINTER_INPUT_TYPE> {
    type Function = unsafe extern "system" fn(u32, *mut POINTER_INPUT_TYPE) -> BOOL;
    static FUNCTION: OnceLock<Option<Function>> = OnceLock::new();
    let function = (*FUNCTION.get_or_init(|| {
        system_proc("user32.dll", c"GetPointerType").map(|p| unsafe { std::mem::transmute(p) })
    }))?;
    let mut pointer_type = POINTER_INPUT_TYPE(0);
    if unsafe { function(pointer_id, &mut pointer_type) }.as_bool() {
        Some(pointer_type)
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Desktop Window Manager (Aero) state
// ---------------------------------------------------------------------------

/// Windows 7 windowed DXGI swap chains present through DWM. When composition is
/// disabled, `Present` falls back to a GDI blit and moving/resizing the window
/// produces smearing/black artifacts. Try to enable composition (a user setting
/// that applications are allowed to change) and report the resulting state.
pub(crate) fn ensure_desktop_composition() -> bool {
    use windows::Win32::Graphics::Dwm::{
        DWM_EC_ENABLECOMPOSITION, DwmEnableComposition, DwmIsCompositionEnabled,
    };

    unsafe {
        let enabled = match DwmIsCompositionEnabled() {
            Ok(enabled) => enabled,
            Err(error) => {
                log::warn!("DWM composition state is unavailable ({error}); continuing without it");
                return false;
            }
        };
        if enabled.as_bool() {
            log::info!("DWM desktop composition is enabled");
            return true;
        }

        log::warn!("DWM desktop composition is disabled; trying to enable Aero composition");
        match DwmEnableComposition(DWM_EC_ENABLECOMPOSITION) {
            Ok(()) => {}
            Err(error) => log::warn!("DwmEnableComposition failed: {error}"),
        }
        let now = DwmIsCompositionEnabled()
            .map(|enabled| enabled.as_bool())
            .unwrap_or(false);
        log::info!("DWM desktop composition after enable attempt: {now}");
        now
    }
}

// ---------------------------------------------------------------------------
// Runtime fallback when the hardware driver keeps losing the device
// ---------------------------------------------------------------------------

/// Set after the hardware device has been lost repeatedly. Subsequent device
/// re-creation switches to the WARP software rasterizer instead of looping on a
/// broken driver (e.g. VirtualBox's D3D11 shim).
static FORCE_WARP_NOW: AtomicBool = AtomicBool::new(false);

pub(crate) fn schedule_warp_fallback() {
    FORCE_WARP_NOW.store(true, Ordering::Release);
}

pub(crate) fn warp_fallback_requested() -> bool {
    FORCE_WARP_NOW.load(Ordering::Acquire)
}

/// Whether the user explicitly asked for software rendering.
static FORCE_WARP_OVERRIDE: AtomicBool = AtomicBool::new(false);

pub(crate) fn set_force_warp(value: bool) {
    FORCE_WARP_OVERRIDE.store(value, Ordering::Release);
}

pub(crate) fn force_warp_env() -> bool {
    FORCE_WARP_OVERRIDE.load(Ordering::Acquire)
        || std::env::var("GPUI_FORCE_WARP")
            .is_ok_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
}

/// Show a blocking error dialog (used when rendering cannot continue).
pub(crate) fn show_error_dialog(text: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    let text: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    let caption: Vec<u16> = "gpui_win7".encode_utf16().chain(Some(0)).collect();
    unsafe {
        MessageBoxW(
            None,
            windows::core::PCWSTR(text.as_ptr()),
            windows::core::PCWSTR(caption.as_ptr()),
            MB_OK | MB_ICONERROR,
        );
    }
}
