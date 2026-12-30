use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, BOOL, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowW, GetClassNameW, GetWindowRect,
};

use super::from_wide;

unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let vec = &mut *(lparam.0 as *mut Vec<HWND>);
    vec.push(hwnd);
    BOOL(1)
}

pub fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let n = unsafe { GetClassNameW(hwnd, &mut buf) };
    from_wide(&buf[..n.max(0) as usize])
}

pub fn rect(hwnd: HWND) -> Option<RECT> {
    let mut rc = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut rc) }.is_ok() {
        Some(rc)
    } else {
        None
    }
}

pub fn monitor_rect(hwnd: HWND) -> Option<RECT> {
    unsafe {
        let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(mon, &mut mi).as_bool() {
            Some(mi.rcMonitor)
        } else {
            None
        }
    }
}

pub fn primary() -> Option<HWND> {
    unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.ok()
}

pub fn all_taskbars() -> Vec<HWND> {
    let mut out = Vec::new();
    if let Some(p) = primary() {
        out.push(p);
    }
    let mut all: Vec<HWND> = Vec::new();
    unsafe {
        let lp = LPARAM(&mut all as *mut Vec<HWND> as isize);
        let _ = EnumWindows(Some(enum_proc), lp);
    }
    for h in all {
        if class_name(h) == "Shell_SecondaryTrayWnd" && !out.contains(&h) {
            out.push(h);
        }
    }
    out
}
