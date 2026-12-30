use windows::core::{w, PCWSTR};
use windows::Win32::UI::WindowsAndMessaging::RegisterWindowMessageW;

pub const WM_APP: u32 = 0x8000;
pub const TBM_MSG_ARM: u32 = WM_APP + 1;
pub const TBM_MSG_QUERY: u32 = WM_APP + 2;

pub const DAEMON_CLASS: &str = "TbmDaemonWnd";
pub const DAEMON_CLASS_W: PCWSTR = w!("TbmDaemonWnd");

pub const BIT_RUNNING: usize = 1;
pub const BIT_ENABLED: usize = 2;
pub const BIT_FORCED: usize = 4;
pub const BIT_MAXIMIZED: usize = 8;
pub const BIT_OVERLAP: usize = 16;
pub const BIT_SUPPRESSED: usize = 32;
pub const BIT_HOLD: usize = 64;

pub fn taskbar_created() -> u32 {
    unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) }
}
