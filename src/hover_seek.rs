//! Windows input for seeking over the main window while another app has focus.
use crate::player::controller::player;
use futures::{StreamExt, channel::mpsc};
use gpui_kit::{App, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::cell::RefCell;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_LEFT, VK_LWIN, VK_MENU, VK_RIGHT, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTDEVICE_FLAGS, RAWINPUTHEADER,
    RAWKEYBOARD, RID_INPUT, RIDEV_INPUTSINK, RIDEV_REMOVE, RIM_TYPEKEYBOARD,
    RegisterRawInputDevices,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    GA_ROOT, GetAncestor, GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId,
    RIM_INPUTSINK, WM_INPUT, WM_KEYDOWN, WM_NCDESTROY, WindowFromPoint,
};

const SUBCLASS_ID: usize = 2;

thread_local! {
    static SEEK_KEYS: RefCell<Option<mpsc::Sender<bool>>> = const { RefCell::new(None) };
}

pub(crate) fn init(window: &Window, cx: &mut App) {
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return;
    };
    let hwnd = HWND(handle.hwnd.get() as _);
    // SAFETY: this is the main window on its owning thread.
    unsafe {
        if !SetWindowSubclass(hwnd, Some(window_message), SUBCLASS_ID, 0).as_bool() {
            return;
        }
        if register_keyboard(hwnd, RIDEV_INPUTSINK).is_err() {
            let _ = RemoveWindowSubclass(hwnd, Some(window_message), SUBCLASS_ID);
            return;
        }
    }
    let (send, mut keys) = mpsc::channel(8);
    SEEK_KEYS.with(|sender| *sender.borrow_mut() = Some(send));
    cx.spawn(async move |cx| {
        while let Some(forward) = keys.next().await {
            let _ = cx.update(|cx| {
                player(cx).update(cx, |pl, cx| {
                    if pl.video.is_some() {
                        pl.seek_keyboard_step(forward, cx);
                        cx.notify();
                    }
                })
            });
        }
    })
    .detach();
}

fn register_keyboard(hwnd: HWND, flags: RAWINPUTDEVICE_FLAGS) -> windows::core::Result<()> {
    let device = RAWINPUTDEVICE {
        usUsagePage: 0x01,
        usUsage: 0x06,
        dwFlags: flags,
        hwndTarget: hwnd,
    };
    // SAFETY: the device describes the generic desktop keyboard and either targets
    // the live main HWND or uses a null target for RIDEV_REMOVE.
    unsafe { RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32) }
}

extern "system" fn window_message(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if message == WM_INPUT && wparam.0 & 0xff == RIM_INPUTSINK as usize {
        if let Some(forward) = hovered_arrow(hwnd, lparam) {
            SEEK_KEYS.with(|sender| {
                if let Some(sender) = sender.borrow_mut().as_mut() {
                    let _ = sender.try_send(forward);
                }
            });
        }
    } else if message == WM_NCDESTROY {
        let _ = register_keyboard(HWND::default(), RIDEV_REMOVE);
        SEEK_KEYS.with(|sender| *sender.borrow_mut() = None);
        // SAFETY: the HWND and callback belong to this subclass on the window thread.
        unsafe {
            let _ = RemoveWindowSubclass(hwnd, Some(window_message), SUBCLASS_ID);
        }
    }
    // SAFETY: forward the original window message to the rest of the subclass chain.
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

fn hovered_arrow(hwnd: HWND, lparam: LPARAM) -> Option<bool> {
    let mut cursor = POINT::default();
    let mut foreground_process = 0;
    // SAFETY: both out parameters are writable and lparam is a live WM_INPUT handle.
    unsafe {
        if GetCursorPos(&mut cursor).is_err()
            || GetAncestor(WindowFromPoint(cursor), GA_ROOT) != hwnd
        {
            return None;
        }
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut foreground_process));
        if foreground_process == std::process::id() {
            return None;
        }
        let mut input = RAWINPUT::default();
        let mut size = size_of::<RAWINPUT>() as u32;
        let header_size = size_of::<RAWINPUTHEADER>() as u32;
        let read = GetRawInputData(
            HRAWINPUT(lparam.0 as _),
            RID_INPUT,
            Some((&mut input as *mut RAWINPUT).cast()),
            &mut size,
            header_size,
        );
        if read == u32::MAX
            || read < header_size + size_of::<RAWKEYBOARD>() as u32
            || input.header.dwType != RIM_TYPEKEYBOARD.0
        {
            return None;
        }
        let key = input.data.keyboard;
        if key.Message != WM_KEYDOWN {
            return None;
        }
        let forward = match key.VKey {
            k if k == VK_LEFT.0 => false,
            k if k == VK_RIGHT.0 => true,
            _ => return None,
        };
        if [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN]
            .iter()
            .any(|key| GetAsyncKeyState(i32::from(key.0)) < 0)
        {
            return None;
        }
        Some(forward)
    }
}
