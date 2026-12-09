//! Raw relative mouse input for the Win32 window when the native bridge is unavailable.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::UI::Input::{
    GetRawInputData, MOUSE_MOVE_ABSOLUTE, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT,
    RIM_TYPEMOUSE, RegisterRawInputDevices,
};
use windows_sys::Win32::UI::WindowsAndMessaging::RI_MOUSE_WHEEL;

#[derive(Default)]
pub(super) struct Motion {
    pub dx: f64,
    pub dy: f64,
    pub scroll: f64,
    pub pressed: u32,
}

static REGISTERED: AtomicUsize = AtomicUsize::new(0);
static MOTION: Mutex<Motion> = Mutex::new(Motion {
    dx: 0.0,
    dy: 0.0,
    scroll: 0.0,
    pressed: 0,
});

pub(in crate::modules) fn register_raw_mouse(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    let mouse = RAWINPUTDEVICE {
        usUsagePage: 1,
        usUsage: 2,
        dwFlags: 0,
        hwndTarget: hwnd,
    };
    // SAFETY: the device record lives for the call and the target window is ours.
    let ok = unsafe { RegisterRawInputDevices(&mouse, 1, size_of::<RAWINPUTDEVICE>() as u32) };
    if ok != 0 {
        REGISTERED.store(hwnd as usize, Ordering::Release);
    }
}

pub(in crate::modules) fn raw_mouse_message(hwnd: HWND, message: LPARAM) {
    if REGISTERED.load(Ordering::Acquire) != hwnd as usize {
        return;
    }
    let mut raw = RAWINPUT::default();
    let mut size = size_of::<RAWINPUT>() as u32;
    // SAFETY: WM_INPUT supplied the handle and raw has the stated capacity.
    let read = unsafe {
        GetRawInputData(
            message as _,
            RID_INPUT,
            (&raw mut raw).cast(),
            &mut size,
            size_of::<RAWINPUTHEADER>() as u32,
        )
    };
    if read != size_of::<RAWINPUT>() as u32 || raw.header.dwType != RIM_TYPEMOUSE {
        return;
    }
    // SAFETY: the header identifies a complete fixed-size mouse packet.
    let (mouse, buttons) = unsafe {
        let mouse = raw.data.mouse;
        (mouse, mouse.Anonymous.Anonymous)
    };
    let mut motion = MOTION.lock().unwrap_or_else(|e| e.into_inner());
    if mouse.usFlags & MOUSE_MOVE_ABSOLUTE == 0 {
        motion.dx += f64::from(mouse.lLastX);
        motion.dy += f64::from(mouse.lLastY);
    }
    let flags = u32::from(buttons.usButtonFlags);
    if flags & RI_MOUSE_WHEEL != 0 {
        motion.scroll += f64::from(buttons.usButtonData as i16);
    }
    for button in 0..5 {
        if flags & (1 << (button * 2)) != 0 {
            motion.pressed |= 1 << button;
        }
    }
}

pub(super) fn take(hwnd: HWND) -> Option<Motion> {
    (REGISTERED.load(Ordering::Acquire) == hwnd as usize)
        .then(|| std::mem::take(&mut *MOTION.lock().unwrap_or_else(|e| e.into_inner())))
}
