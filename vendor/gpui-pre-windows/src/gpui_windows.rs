#![cfg(target_os = "windows")]

mod clipboard;
mod destination_list;
mod dialog;
mod direct_manipulation;
mod direct_write;
mod directx_atlas;
mod directx_devices;
mod directx_renderer;
mod dispatcher;
mod display;
mod events;
mod keyboard;
mod platform;
mod system_notifications;
mod system_settings;
mod util;
mod vsync;
mod window;
mod wrapper;

pub(crate) use clipboard::*;
pub(crate) use destination_list::*;
pub(crate) use direct_write::*;
pub(crate) use directx_atlas::*;
pub(crate) use directx_devices::*;
pub(crate) use directx_renderer::*;
pub(crate) use dispatcher::*;
pub(crate) use display::*;
pub(crate) use events::*;
pub(crate) use keyboard::*;
pub(crate) use platform::*;
pub(crate) use system_notifications::*;
pub(crate) use system_settings::*;
pub(crate) use util::*;
pub(crate) use vsync::*;
pub(crate) use window::*;
pub(crate) use wrapper::*;

pub use platform::WindowsPlatform;

pub(crate) use windows::Win32::Foundation::HWND;

// GPUI has no Windows surface primitive. Reserve an otherwise invalid border
// colour on a borderless quad to carry the cutout through GPUI's paint order.
pub(crate) const VIDEO_CUTOUT: gpui::Hsla = gpui::Hsla { h: -1.0, s: -1.0, l: -1.0, a: 0.0 };

/// Reveal an embedded native video window below this part of the GPUI scene.
/// Paint this between the viewport background and its controls.
pub fn paint_video_cutout(
    window: &mut gpui::Window,
    bounds: gpui::Bounds<gpui::Pixels>,
    corners: gpui::Corners<gpui::Pixels>,
) {
    window.paint_quad(gpui::quad(
        bounds,
        corners,
        gpui::black(),
        gpui::Edges::all(gpui::px(0.0)),
        VIDEO_CUTOUT,
        gpui::BorderStyle::default(),
    ));
}
