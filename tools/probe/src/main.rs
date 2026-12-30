use std::ffi::c_void;
use std::mem::size_of;

use windows::core::{s, w, PCWSTR, PWSTR};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegEnumValueW, RegOpenKeyExW, RegQueryValueExW, HKEY,
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_BINARY, REG_DWORD, REG_VALUE_TYPE,
};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::Shell::{
    SHAppBarMessage, SHQueryUserNotificationState, APPBARDATA, ABM_GETSTATE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, FindWindowW, GetClassNameW, GetSystemMetrics, GetWindowRect,
    GetWindowThreadProcessId, RegisterWindowMessageW, SM_CXSCREEN, SM_CYSCREEN,
};

fn wide(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let n = unsafe { GetClassNameW(hwnd, &mut buf) };
    wide(&buf[..n.max(0) as usize])
}

fn open_key(root: HKEY, sub: PCWSTR) -> Option<HKEY> {
    unsafe {
        let mut h = HKEY::default();
        if RegOpenKeyExW(root, sub, 0, KEY_READ, &mut h).is_ok() {
            Some(h)
        } else {
            None
        }
    }
}

fn query_bytes(h: HKEY, name: PCWSTR) -> Option<(REG_VALUE_TYPE, Vec<u8>)> {
    unsafe {
        let mut ty = REG_VALUE_TYPE::default();
        let mut cb: u32 = 0;
        if RegQueryValueExW(h, name, None, Some(&mut ty), None, Some(&mut cb)).0 != 0 || cb == 0 {
            return None;
        }
        let mut buf = vec![0u8; cb as usize];
        if RegQueryValueExW(h, name, None, Some(&mut ty), Some(buf.as_mut_ptr()), Some(&mut cb)).0
            != 0
        {
            return None;
        }
        buf.truncate(cb as usize);
        Some((ty, buf))
    }
}

fn query_string(h: HKEY, name: PCWSTR) -> Option<String> {
    let (_, buf) = query_bytes(h, name)?;
    let units: Vec<u16> = buf
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    Some(wide(&units))
}

fn query_dword(h: HKEY, name: PCWSTR) -> Option<u32> {
    let (_, buf) = query_bytes(h, name)?;
    let b: [u8; 4] = buf.get(..4)?.try_into().ok()?;
    Some(u32::from_le_bytes(b))
}

fn enum_subkeys(h: HKEY) -> Vec<String> {
    let mut out = Vec::new();
    unsafe {
        let mut i = 0u32;
        loop {
            let mut buf = [0u16; 256];
            let mut len = buf.len() as u32;
            let r = RegEnumKeyExW(
                h,
                i,
                PWSTR(buf.as_mut_ptr()),
                &mut len,
                None,
                PWSTR::null(),
                None,
                None,
            );
            if r.0 != 0 {
                break;
            }
            out.push(String::from_utf16_lossy(&buf[..len as usize]));
            i += 1;
        }
    }
    out
}

fn enum_value_names(h: HKEY) -> Vec<String> {
    let mut out = Vec::new();
    unsafe {
        let mut i = 0u32;
        loop {
            let mut buf = [0u16; 512];
            let mut len = buf.len() as u32;
            let mut ty: u32 = 0;
            let r = RegEnumValueW(
                h,
                i,
                PWSTR(buf.as_mut_ptr()),
                &mut len,
                None,
                Some(&mut ty),
                None,
                None,
            );
            if r.0 != 0 {
                break;
            }
            out.push(String::from_utf16_lossy(&buf[..len as usize]));
            i += 1;
        }
    }
    out
}

unsafe extern "system" fn collect_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let vec = &mut *(lparam.0 as *mut Vec<HWND>);
    vec.push(hwnd);
    BOOL(1)
}

fn collect(hwnd: HWND, children: bool) -> Vec<HWND> {
    let mut vec: Vec<HWND> = Vec::new();
    unsafe {
        let lp = LPARAM(&mut vec as *mut Vec<HWND> as isize);
        if children {
            let _ = EnumChildWindows(hwnd, Some(collect_proc), lp);
        } else {
            let _ = EnumWindows(Some(collect_proc), lp);
        }
    }
    vec
}

fn print_windows_version() {
    println!("== version ==");
    unsafe {
        if let Some(h) = open_key(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"),
        ) {
            println!("product: {:?}", query_string(h, w!("ProductName")));
            println!("display_version: {:?}", query_string(h, w!("DisplayVersion")));
            println!("current_build: {:?}", query_string(h, w!("CurrentBuild")));
            println!("build_number: {:?}", query_string(h, w!("CurrentBuildNumber")));
            println!("ubr: {:?}", query_dword(h, w!("UBR")));
            println!("edition_id: {:?}", query_string(h, w!("EditionID")));
            println!("installation_type: {:?}", query_string(h, w!("InstallationType")));
            let _ = RegCloseKey(h);
        } else {
            println!("version key: unreadable");
        }
    }
}

fn print_window(tag: &str, hwnd: HWND) {
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let mut rc = RECT::default();
        let _ = GetWindowRect(hwnd, &mut rc);
        println!(
            "{tag}: hwnd=0x{:x} class={} pid={pid} rect=({}, {}, {}, {}) size={}x{}",
            hwnd.0 as isize,
            class_name(hwnd),
            rc.left,
            rc.top,
            rc.right,
            rc.bottom,
            rc.right - rc.left,
            rc.bottom - rc.top
        );
        let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(mon, &mut mi).as_bool() {
            println!(
                "{tag}: monitor=({}, {}, {}, {}) work=({}, {}, {}, {})",
                mi.rcMonitor.left,
                mi.rcMonitor.top,
                mi.rcMonitor.right,
                mi.rcMonitor.bottom,
                mi.rcWork.left,
                mi.rcWork.top,
                mi.rcWork.right,
                mi.rcWork.bottom
            );
        }
    }
}

fn print_taskbar() -> Option<HWND> {
    println!("== taskbar windows ==");
    let primary = unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.ok();
    match primary {
        Some(h) => print_window("primary", h),
        None => {
            println!("primary: NOT FOUND");
            return None;
        }
    }
    let mut secondary = Vec::new();
    for h in collect(HWND::default(), false) {
        if class_name(h) == "Shell_SecondaryTrayWnd" {
            secondary.push(h);
        }
    }
    println!("secondary_count: {}", secondary.len());
    for (i, h) in secondary.iter().enumerate() {
        print_window(&format!("secondary[{i}]"), *h);
    }
    println!("screen: {}x{} dpi={}", unsafe { GetSystemMetrics(SM_CXSCREEN) }, unsafe {
        GetSystemMetrics(SM_CYSCREEN)
    }, unsafe { GetDpiForSystem() });
    primary
}

fn print_stuck_rects() {
    println!("== stuck rects ==");
    unsafe {
        if let Some(h) = open_key(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StuckRects3"),
        ) {
            match query_bytes(h, w!("Settings")) {
                Some((ty, buf)) => {
                    println!("stuckrects3: ty={} len={}", ty.0, buf.len());
                    let hex: Vec<String> = buf.iter().take(32).map(|b| format!("{b:02x}")).collect();
                    println!("stuckrects3_bytes: {}", hex.join(" "));
                    if buf.len() >= 16 {
                        let autohide = buf[8] & 0x03;
                        let edge = u32::from_le_bytes([buf[12], buf[13], buf[14], buf[15]]);
                        let edge_name = match edge {
                            0 => "left",
                            1 => "top",
                            2 => "right",
                            3 => "bottom",
                            _ => "unknown",
                        };
                        println!("stuckrects3_byte8: 0x{:02x} (autohide_bits={})", buf[8], autohide);
                        println!("stuckrects3_dword12_edge: {edge} ({edge_name})");
                    }
                }
                None => println!("stuckrects3: Settings value missing"),
            }
            let _ = RegCloseKey(h);
        } else {
            println!("stuckrects3: key missing");
        }
        if let Some(h) = open_key(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StuckRects2"),
        ) {
            println!("stuckrects2: present");
            let _ = RegCloseKey(h);
        } else {
            println!("stuckrects2: absent");
        }
        let _ = REG_BINARY;
        let _ = REG_DWORD;
    }
}

fn print_abm() {
    println!("== appbar ==");
    unsafe {
        let mut abd = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            ..Default::default()
        };
        let state = SHAppBarMessage(ABM_GETSTATE, &mut abd);
        println!(
            "abm_getstate: raw=0x{state:x} autohide={} always_on_top={}",
            state & 1 != 0,
            state & 2 != 0
        );
        let mut pos = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            ..Default::default()
        };
        let ok = SHAppBarMessage(windows::Win32::UI::Shell::ABM_GETTASKBARPOS, &mut pos);
        println!(
            "abm_gettaskbarpos: ok={ok} edge={} rect=({}, {}, {}, {})",
            pos.uEdge, pos.rc.left, pos.rc.top, pos.rc.right, pos.rc.bottom
        );
    }
}

fn print_notify_settings() {
    println!("== notify icon settings ==");
    unsafe {
        let root = match open_key(HKEY_CURRENT_USER, w!("Control Panel\\NotifyIconSettings")) {
            Some(h) => h,
            None => {
                println!("key: MISSING");
                return;
            }
        };
        let root_values = enum_value_names(root);
        println!("root_values: {root_values:?}");
        let order_like: Vec<&String> = root_values
            .iter()
            .filter(|n| n.to_ascii_lowercase().contains("order"))
            .collect();
        println!("root_order_like: {order_like:?}");
        let order_buf = query_bytes(root, w!("UIOrderList"));
        if let Some((ty, buf)) = &order_buf {
            let head: Vec<String> = buf.iter().take(32).map(|b| format!("{b:02x}")).collect();
            println!("ui_order_list: ty={} len={} head={}", ty.0, buf.len(), head.join(" "));
        }

        let subs = enum_subkeys(root);
        println!("subkey_count: {}", subs.len());
        if let Some((_, buf)) = &order_buf {
            let ids: Vec<String> = buf
                .chunks_exact(8)
                .map(|c| u64::from_le_bytes(c.try_into().unwrap()).to_string())
                .collect();
            let matched = ids.iter().filter(|id| subs.contains(id)).count();
            println!(
                "ui_order_list_entries: {} matched_subkeys: {} unique: {}",
                ids.len(),
                matched,
                ids.iter().collect::<std::collections::HashSet<_>>().len()
            );
        }
        let mut promoted = 0u32;
        let mut with_order = Vec::new();
        let mut entries = Vec::new();
        for name in &subs {
            let wname: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
            let sub = match open_key(root, PCWSTR(wname.as_ptr())) {
                Some(h) => h,
                None => continue,
            };
            let path = query_string(sub, w!("ExecutablePath")).unwrap_or_default();
            let exec_path_name = if path.is_empty() {
                query_string(sub, w!("ExecutableName")).unwrap_or_default()
            } else if path.len() > 60 {
                format!("...{}", &path[path.len() - 57..])
            } else {
                path
            };
            let is_promoted = query_dword(sub, w!("IsPromoted")).unwrap_or(0);
            if is_promoted != 0 {
                promoted += 1;
            }
            let vals = enum_value_names(sub);
            for v in &vals {
                if v.to_ascii_lowercase().contains("order") {
                    with_order.push(format!("{name}:{v}"));
                }
            }
            if entries.len() < 3 {
                entries.push(format!(
                    "{name} promoted={is_promoted} path={exec_path_name:?} values={vals:?}"
                ));
            }
            let _ = RegCloseKey(sub);
        }
        println!("promoted_count: {promoted}");
        println!("subkey_order_like: {with_order:?}");
        for e in entries {
            println!("  {e}");
        }
        let _ = RegCloseKey(root);
    }
}

#[repr(C)]
struct AccentPolicy {
    state: i32,
    flags: i32,
    gradient: u32,
    anim: i32,
}

#[repr(C)]
struct WcaData {
    attrib: i32,
    data: *mut c_void,
    size: usize,
}

type WcaFn = unsafe extern "system" fn(isize, *mut WcaData) -> i32;

fn print_look(primary: Option<HWND>, do_look: bool) {
    println!("== composition attribute ==");
    unsafe {
        let hmod = match GetModuleHandleW(w!("user32.dll")) {
            Ok(h) => h,
            Err(_) => {
                println!("user32: unavailable");
                return;
            }
        };
        let proc = GetProcAddress(hmod, s!("SetWindowCompositionAttribute"));
        match proc {
            Some(p) => {
                println!("set_window_composition_attribute: found at 0x{:x}", p as usize);
                if do_look {
                    let hwnd = match primary {
                        Some(h) => h,
                        None => {
                            println!("look_test: skipped (no taskbar)");
                            return;
                        }
                    };
                    let f: WcaFn = std::mem::transmute(p);
                    let mut policy = AccentPolicy {
                        state: 4,
                        flags: 0x20 | 0x40,
                        gradient: 0xCC20_2020,
                        anim: 0,
                    };
                    let mut data = WcaData {
                        attrib: 19,
                        data: &mut policy as *mut AccentPolicy as *mut c_void,
                        size: size_of::<AccentPolicy>(),
                    };
                    let r = f(hwnd.0 as isize, &mut data);
                    println!("look_test apply acrylic: ret={r}");
                    std::thread::sleep(std::time::Duration::from_millis(400));
                    let mut off = AccentPolicy {
                        state: 0,
                        flags: 0,
                        gradient: 0,
                        anim: 0,
                    };
                    let mut data = WcaData {
                        attrib: 19,
                        data: &mut off as *mut AccentPolicy as *mut c_void,
                        size: size_of::<AccentPolicy>(),
                    };
                    let r = f(hwnd.0 as isize, &mut data);
                    println!("look_test restore disabled: ret={r}");
                } else {
                    println!("look_test: skipped (pass --look to apply acrylic briefly and restore)");
                }
            }
            None => println!("set_window_composition_attribute: NOT EXPORTED"),
        }
    }
}

fn print_xaml_hosts(primary: Option<HWND>) {
    println!("== xaml hosts ==");
    let Some(h) = primary else {
        println!("skipped (no taskbar)");
        return;
    };
    for c in collect(h, true) {
        let cn = class_name(c);
        if cn.is_empty() {
            continue;
        }
        let lower = cn.to_ascii_lowercase();
        if lower.contains("xaml") || lower.contains("contentbridge") || lower.contains("composition") {
            println!("child: class={cn} hwnd=0x{:x}", c.0 as isize);
        }
    }
}

fn print_notification_state() {
    println!("== user notification state ==");
    unsafe {
        match SHQueryUserNotificationState() {
            Ok(s) => println!("state: {} (raw={})", s.0, s.0),
            Err(e) => println!("error: {e}"),
        }
    }
}

fn print_taskbar_created_msg() {
    let msg = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    println!("taskbar_created_msg: 0x{msg:x}");
}

fn print_memory() {
    unsafe {
        let mut pmc = PROCESS_MEMORY_COUNTERS {
            cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            ..Default::default()
        };
        let _ = GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb);
        println!("== probe process ==");
        println!(
            "working_set_kb: {} peak_working_set_kb: {} pagefile_kb: {}",
            pmc.WorkingSetSize / 1024,
            pmc.PeakWorkingSetSize / 1024,
            pmc.PagefileUsage / 1024
        );
    }
}

fn main() {
    let do_look = std::env::args().any(|a| a == "--look");
    println!("== taskbar manager probe (M0) ==");
    print_windows_version();
    let primary = print_taskbar();
    print_stuck_rects();
    print_abm();
    print_notify_settings();
    print_look(primary, do_look);
    print_xaml_hosts(primary);
    print_notification_state();
    print_taskbar_created_msg();
    print_memory();
}
