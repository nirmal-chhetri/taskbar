use std::mem::size_of;

use windows::Win32::Foundation::LPARAM;
use windows::Win32::UI::Shell::{
    SHAppBarMessage, APPBARDATA, ABM_GETSTATE, ABM_SETSTATE, ABS_ALWAYSONTOP, ABS_AUTOHIDE,
};

pub fn is_enabled() -> bool {
    unsafe {
        let mut abd = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            ..Default::default()
        };
        let state = SHAppBarMessage(ABM_GETSTATE, &mut abd) as u32;
        state & ABS_AUTOHIDE != 0
    }
}

pub fn set(enable: bool) -> Result<(), String> {
    let before = is_enabled();
    if before == enable {
        return Ok(());
    }
    unsafe {
        let mut abd = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            lParam: LPARAM(if enable { ABS_AUTOHIDE } else { ABS_ALWAYSONTOP } as isize),
            ..Default::default()
        };
        SHAppBarMessage(ABM_SETSTATE, &mut abd);
    }
    let now = is_enabled();
    if now == enable {
        Ok(())
    } else {
        Err(format!(
            "auto-hide change to {} did not stick (reads {})",
            on_off(enable),
            on_off(now)
        ))
    }
}

pub fn on_off(v: bool) -> &'static str {
    if v {
        "on"
    } else {
        "off"
    }
}
