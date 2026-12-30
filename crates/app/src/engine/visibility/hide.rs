use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE, SW_SHOW};

use crate::engine::state;
use crate::win::hwnd;

const FLAG: &str = common::HIDDEN_MARKER;

pub fn is_marked() -> bool {
    state::read_marker(FLAG).is_some()
}

pub fn hide_all() -> Result<usize, String> {
    let bars = hwnd::all_taskbars();
    if bars.is_empty() {
        return Err("no taskbar window found".into());
    }
    for h in &bars {
        unsafe {
            let _ = ShowWindow(*h, SW_HIDE);
        }
    }
    state::write_marker(FLAG, "hidden");
    Ok(bars.len())
}

pub fn show_all() -> Result<usize, String> {
    let bars = hwnd::all_taskbars();
    if bars.is_empty() {
        return Err("no taskbar window found".into());
    }
    for h in &bars {
        unsafe {
            let _ = ShowWindow(*h, SW_SHOW);
        }
    }
    state::delete_marker(FLAG);
    Ok(bars.len())
}

pub fn recover_if_needed() -> bool {
    if is_marked() {
        let _ = show_all();
        true
    } else {
        false
    }
}
