//! A Win32 child beneath GPUI's composition layer. libmpv presents directly to
//! the display while the app continues to paint and handle input above it.
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::{Bounds, Pixels, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, IDXGIOutput6, Common::DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020};
use windows::Win32::Graphics::Gdi::{ClientToScreen, HMONITOR, MONITOR_DEFAULTTONEAREST, MonitorFromRect};
use windows::Win32::System::SystemServices::SS_BLACKRECT;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Interface, w};

#[derive(Default)]
pub(super) struct Placement {
    display: Cell<Option<(HMONITOR, Instant, bool)>>,
    viewport: RefCell<Option<Rc<Viewport>>>,
    aspect: Cell<Option<super::aspect::Mode>>,
}

impl Placement {
    pub(super) fn set_aspect(&self, mode: super::aspect::Mode) -> bool {
        self.aspect.replace(Some(mode)) != Some(mode)
    }

    pub(super) fn reset_aspect(&self) {
        self.aspect.set(None);
    }

    pub(super) fn update(&self, window: &Window, bounds: Bounds<Pixels>) -> Option<Rc<Viewport>> {
        let handle = HasWindowHandle::window_handle(window).ok()?;
        let RawWindowHandle::Win32(handle) = handle.as_raw() else { return None };
        let parent = HWND(handle.hwnd.get() as _);
        if unsafe { GetWindowLongPtrW(parent, GWL_EXSTYLE) } & WS_EX_NOREDIRECTIONBITMAP.0 as isize == 0 {
            return None;
        }
        let scale = window.scale_factor();
        let pixels = |p: Pixels| (f32::from(p) * scale).round() as i32;
        let rect = RECT {
            left: pixels(bounds.left()), top: pixels(bounds.top()),
            right: pixels(bounds.right()), bottom: pixels(bounds.bottom()),
        };
        if rect.right <= rect.left || rect.bottom <= rect.top || !self.is_hdr(parent, rect) {
            return None;
        }
        let mut cached = self.viewport.borrow_mut();
        if cached.as_ref().is_none_or(|viewport| viewport.parent != parent) {
            *cached = Some(Rc::new(Viewport::new(parent).ok()?));
        }
        let viewport = cached.as_ref()?;
        viewport.place(rect).ok()?;
        Some(viewport.clone())
    }

    fn is_hdr(&self, parent: HWND, rect: RECT) -> bool {
        let mut origin = POINT::default();
        if !unsafe { ClientToScreen(parent, &mut origin) }.as_bool() {
            return false;
        }
        let screen_rect = RECT {
            left: rect.left + origin.x, top: rect.top + origin.y,
            right: rect.right + origin.x, bottom: rect.bottom + origin.y,
        };
        let monitor = unsafe { MonitorFromRect(&screen_rect, MONITOR_DEFAULTTONEAREST) };
        if let Some((previous, checked_at, hdr)) = self.display.get() {
            if previous == monitor && checked_at.elapsed() < Duration::from_secs(1) {
                return hdr;
            }
        }
        let hdr = monitor_is_hdr(monitor);
        self.display.set(Some((monitor, Instant::now(), hdr)));
        hdr
    }
}

fn monitor_is_hdr(monitor: HMONITOR) -> bool {
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else { return false };
        for adapter_index in 0.. {
            let Ok(adapter) = factory.EnumAdapters1(adapter_index) else { break };
            for output_index in 0.. {
                let Ok(output) = adapter.EnumOutputs(output_index) else { break };
                let Ok(output) = output.cast::<IDXGIOutput6>() else { continue };
                let Ok(desc) = output.GetDesc1() else { continue };
                if desc.Monitor == monitor {
                    return desc.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020;
                }
            }
        }
    }
    false
}

pub(super) struct Viewport {
    parent: HWND,
    child: HWND,
    rect: Cell<Option<RECT>>,
}

impl Viewport {
    fn new(parent: HWND) -> windows::core::Result<Self> {
        // Disabled children leave mouse and keyboard handling with the parent.
        let child = unsafe {
            CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!(""),
                WS_CHILD | WS_VISIBLE | WS_DISABLED | WINDOW_STYLE(SS_BLACKRECT.0),
                0, 0, 0, 0, Some(parent), None, None, None)?
        };
        Ok(Self { parent, child, rect: Cell::new(None) })
    }

    fn place(&self, rect: RECT) -> windows::core::Result<()> {
        if self.rect.get() != Some(rect) {
            unsafe {
                SetWindowPos(self.child, None, rect.left, rect.top,
                    rect.right - rect.left, rect.bottom - rect.top, SWP_NOACTIVATE | SWP_NOZORDER)?;
            }
            self.rect.set(Some(rect));
        }
        Ok(())
    }

    pub(super) fn id(&self) -> isize {
        self.child.0 as isize
    }
}

impl Drop for Viewport {
    fn drop(&mut self) {
        // Both ownership and destruction stay on the GPUI thread.
        unsafe { let _ = DestroyWindow(self.child); }
    }
}
