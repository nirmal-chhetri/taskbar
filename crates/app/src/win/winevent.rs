use std::ffi::c_void;

use windows::Win32::Foundation::HMODULE;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK, WINEVENTPROC};
use windows::Win32::UI::WindowsAndMessaging::{WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS};

pub struct Hook(HWINEVENTHOOK);

impl Drop for Hook {
    fn drop(&mut self) {
        unsafe {
            let _ = UnhookWinEvent(self.0);
        }
    }
}

pub fn hook(event: u32, cb: WINEVENTPROC) -> Option<Hook> {
    let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
    let h = unsafe {
        SetWinEventHook(
            event,
            event,
            HMODULE(std::ptr::null_mut::<c_void>()),
            cb,
            0,
            0,
            flags,
        )
    };
    if h.0.is_null() {
        None
    } else {
        Some(Hook(h))
    }
}
