use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::Duration;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::HBRUSH;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::HWINEVENTHOOK;
use windows::Win32::UI::Shell::SHQueryUserNotificationState;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetAncestor,
    GetForegroundWindow, GetMessageW, GetWindowLongPtrW, IsZoomed, KillTimer, PostMessageW,
    PostQuitMessage, RegisterClassW, SendMessageTimeoutW, SetTimer, SetWindowLongPtrW,
    TranslateMessage, CREATESTRUCTW, EVENT_OBJECT_LOCATIONCHANGE, EVENT_SYSTEM_FOREGROUND,
    FindWindowW, GA_ROOT, GWLP_USERDATA, HCURSOR, HICON, HMENU, MSG, SMTO_ABORTIFHUNG, WNDCLASSW,
    WNDCLASS_STYLES, WM_CLOSE, WM_DESTROY, WM_ENDSESSION, WM_NCCREATE, WM_QUERYENDSESSION,
    WM_TIMER, WS_EX_TOOLWINDOW, WS_POPUP,
};

use crate::engine::state;
use crate::engine::visibility::{autohide, hide};
use crate::win::{self, hwnd, msg, process, winevent};

const SMART_FLAG: &str = "smart.flag";
const TIMER_EVAL: usize = 1;
const DEBOUNCE_MS: u32 = 120;

static DAEMON_HWND: AtomicIsize = AtomicIsize::new(0);

#[derive(Clone, Copy, Default)]
struct Eval {
    maximized: bool,
    overlap: bool,
    suppressed: bool,
    hold: bool,
}

impl Eval {
    fn want(&self) -> bool {
        !self.hold && !self.suppressed && (self.maximized || self.overlap)
    }
}

struct State {
    original_autohide: bool,
    forced: bool,
    external_guard: bool,
    resting: Vec<RECT>,
    taskbar_created: u32,
    timer_armed: bool,
    shut_down: bool,
    last: Eval,
}

fn taskbar_rects() -> Vec<RECT> {
    hwnd::all_taskbars().iter().filter_map(|h| hwnd::rect(*h)).collect()
}

fn intersects(a: &RECT, b: &RECT) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

fn covers(a: &RECT, b: &RECT) -> bool {
    a.left <= b.left && a.top <= b.top && a.right >= b.right && a.bottom >= b.bottom
}

fn classify(fg: HWND, resting: &[RECT]) -> Eval {
    let mut ev = Eval::default();
    if fg.0.is_null() {
        return ev;
    }
    let cls = hwnd::class_name(fg);
    if cls == "Windows.UI.Core.CoreWindow"
        || cls == "MultitaskingViewFrame"
        || cls == "ForegroundStaging"
    {
        ev.hold = true;
        return ev;
    }
    let ignored = matches!(
        cls.as_str(),
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "Windows.UI.Composition.DesktopWindowContentBridge"
            | "ApplicationManager_DesktopShellWindow"
            | "SysListView32"
    );
    if ignored {
        return ev;
    }
    let quns = unsafe { SHQueryUserNotificationState() }.ok().map(|s| s.0);
    let quns_fs = matches!(quns, Some(2) | Some(3) | Some(4));
    let fg_rect = hwnd::rect(fg);
    let geom_fs = match (&fg_rect, hwnd::monitor_rect(fg)) {
        (Some(r), Some(m)) => covers(r, &m),
        _ => false,
    };
    if quns_fs || geom_fs {
        ev.suppressed = true;
        return ev;
    }
    if unsafe { IsZoomed(fg).as_bool() } {
        ev.maximized = true;
    }
    if let Some(r) = &fg_rect {
        ev.overlap = resting.iter().any(|t| intersects(r, t));
    }
    ev
}

fn evaluate(st: &mut State) {
    let auto = autohide::is_enabled();
    if st.forced && !auto {
        st.forced = false;
        st.external_guard = true;
    }
    if !auto {
        st.resting = taskbar_rects();
    }
    let fg = unsafe { GetForegroundWindow() };
    let ev = classify(fg, &st.resting);
    st.last = ev;
    if ev.hold {
        return;
    }
    if ev.want() {
        if !auto && !st.external_guard && autohide::set(true).is_ok() {
            st.forced = true;
        }
    } else {
        st.external_guard = false;
        if st.forced {
            let _ = autohide::set(false);
            st.forced = false;
        }
    }
}

fn query_bits(st: &State) -> usize {
    let mut bits = msg::BIT_RUNNING | msg::BIT_ENABLED;
    if st.forced {
        bits |= msg::BIT_FORCED;
    }
    if st.last.maximized {
        bits |= msg::BIT_MAXIMIZED;
    }
    if st.last.overlap {
        bits |= msg::BIT_OVERLAP;
    }
    if st.last.suppressed {
        bits |= msg::BIT_SUPPRESSED;
    }
    if st.last.hold {
        bits |= msg::BIT_HOLD;
    }
    bits
}

fn shutdown(st: &mut State) {
    if st.shut_down {
        return;
    }
    st.shut_down = true;
    if st.forced {
        let _ = autohide::set(st.original_autohide);
        st.forced = false;
    }
    state::delete_marker(SMART_FLAG);
}

unsafe extern "system" fn wndproc(hwnd: HWND, m: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if m == WM_NCCREATE {
        let cs = lparam.0 as *const CREATESTRUCTW;
        if !cs.is_null() {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (*cs).lpCreateParams as isize);
        }
        return DefWindowProcW(hwnd, m, wparam, lparam);
    }
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, m, wparam, lparam);
    }
    let st = &mut *ptr;
    match m {
        msg::TBM_MSG_ARM => {
            if !st.timer_armed {
                SetTimer(hwnd, TIMER_EVAL, DEBOUNCE_MS, None);
                st.timer_armed = true;
            }
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_EVAL => {
            st.timer_armed = false;
            let _ = KillTimer(hwnd, TIMER_EVAL);
            evaluate(st);
            LRESULT(0)
        }
        WM_CLOSE => {
            shutdown(st);
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_QUERYENDSESSION => LRESULT(1),
        WM_ENDSESSION => {
            if wparam.0 != 0 {
                shutdown(st);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        msg::TBM_MSG_QUERY => LRESULT(query_bits(st) as isize),
        _ if m == st.taskbar_created => {
            st.resting = taskbar_rects();
            evaluate(st);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, m, wparam, lparam),
    }
}

fn post_arm() {
    let h = DAEMON_HWND.load(Ordering::Relaxed);
    if h != 0 {
        unsafe {
            let _ = PostMessageW(HWND(h as *mut c_void), msg::TBM_MSG_ARM, WPARAM(0), LPARAM(0));
        }
    }
}

unsafe extern "system" fn on_foreground(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    post_arm();
}

unsafe extern "system" fn on_location_change(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if id_object != 0 || id_child != 0 || hwnd.0.is_null() {
        return;
    }
    let fg = GetForegroundWindow();
    if fg.0.is_null() {
        return;
    }
    if hwnd == fg || GetAncestor(hwnd, GA_ROOT) == fg {
        post_arm();
    }
}

pub fn daemon_hwnd() -> Option<HWND> {
    unsafe { FindWindowW(msg::DAEMON_CLASS_W, None) }.ok()
}

pub fn query() -> Option<usize> {
    let h = daemon_hwnd()?;
    unsafe {
        let mut res: usize = 0;
        let r = SendMessageTimeoutW(
            h,
            msg::TBM_MSG_QUERY,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            500,
            Some(&mut res),
        );
        if r.0 != 0 {
            Some(res)
        } else {
            None
        }
    }
}

pub fn stop() -> Result<bool, String> {
    let Some(h) = daemon_hwnd() else {
        return Ok(false);
    };
    unsafe {
        let _ = PostMessageW(h, WM_CLOSE, WPARAM(0), LPARAM(0));
    }
    for _ in 0..100 {
        std::thread::sleep(Duration::from_millis(20));
        if daemon_hwnd().is_none() {
            return Ok(true);
        }
    }
    Err("smart auto-hide did not stop in time".into())
}

pub fn run_daemon() -> Result<(), String> {
    if daemon_hwnd().is_some() {
        return Err("smart auto-hide is already running".into());
    }
    if hide::recover_if_needed() {
        println!("recovered: taskbar was hidden by a previous run; restored");
    }
    if let Some(v) = state::read_marker(SMART_FLAG) {
        let orig = v.trim() == "1";
        let _ = autohide::set(orig);
        state::delete_marker(SMART_FLAG);
        println!("recovered: restored auto-hide to {} from a previous run", autohide::on_off(orig));
    }
    let original_autohide = autohide::is_enabled();
    state::write_marker(SMART_FLAG, if original_autohide { "1" } else { "0" });

    let st = Box::new(State {
        original_autohide,
        forced: false,
        external_guard: false,
        resting: taskbar_rects(),
        taskbar_created: msg::taskbar_created(),
        timer_armed: false,
        shut_down: false,
        last: Eval::default(),
    });
    let raw = Box::into_raw(st);

    let hmod = match unsafe { GetModuleHandleW(w!("kernel32.dll")) } {
        Ok(h) => h,
        Err(e) => {
            state::delete_marker(SMART_FLAG);
            unsafe { drop(Box::from_raw(raw)) };
            return Err(format!("GetModuleHandleW failed: {e}"));
        }
    };
    let wcls = win::wide(msg::DAEMON_CLASS);
    let wc = WNDCLASSW {
        style: WNDCLASS_STYLES(0),
        lpfnWndProc: Some(wndproc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: HINSTANCE(hmod.0),
        hIcon: HICON::default(),
        hCursor: HCURSOR::default(),
        hbrBackground: HBRUSH::default(),
        lpszMenuName: PCWSTR::null(),
        lpszClassName: PCWSTR(wcls.as_ptr()),
    };
    unsafe {
        RegisterClassW(&wc);
    }
    let created = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            PCWSTR(wcls.as_ptr()),
            PCWSTR::null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            HWND::default(),
            HMENU::default(),
            HINSTANCE(hmod.0),
            Some(raw as *const c_void),
        )
    };
    let hwnd = match created {
        Ok(h) => h,
        Err(e) => {
            state::delete_marker(SMART_FLAG);
            unsafe { drop(Box::from_raw(raw)) };
            return Err(format!("CreateWindowExW failed: {e}"));
        }
    };
    DAEMON_HWND.store(hwnd.0 as isize, Ordering::SeqCst);

    let hook_fg = winevent::hook(EVENT_SYSTEM_FOREGROUND, Some(on_foreground));
    let hook_loc = winevent::hook(EVENT_OBJECT_LOCATIONCHANGE, Some(on_location_change));
    if hook_fg.is_none() || hook_loc.is_none() {
        println!("warning: one or more WinEvent hooks failed to install; smart mode will be less responsive");
    }

    process::optimize_background();
    process::trim_working_set();
    evaluate(unsafe { &mut *raw });

    println!(
        "smart auto-hide: running (original auto-hide: {}); run `smart off` to stop",
        autohide::on_off(original_autohide)
    );

    let mut m = MSG::default();
    loop {
        let r = unsafe { GetMessageW(&mut m, HWND::default(), 0, 0) };
        if r.0 <= 0 {
            break;
        }
        unsafe {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }

    shutdown(unsafe { &mut *raw });
    DAEMON_HWND.store(0, Ordering::SeqCst);
    drop(hook_fg);
    drop(hook_loc);
    unsafe {
        let _ = DestroyWindow(hwnd);
        drop(Box::from_raw(raw));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(l: i32, t: i32, rt: i32, b: i32) -> RECT {
        RECT { left: l, top: t, right: rt, bottom: b }
    }

    #[test]
    fn touching_edges_do_not_overlap() {
        let bar = r(0, 816, 1536, 864);
        assert!(!intersects(&r(0, 0, 1536, 816), &bar));
        assert!(intersects(&r(300, 700, 800, 920), &bar));
        assert!(!intersects(&r(0, 0, 1536, 800), &bar));
    }

    #[test]
    fn covers_requires_full_screen() {
        let mon = r(0, 0, 1536, 864);
        assert!(covers(&r(0, 0, 1536, 864), &mon));
        assert!(covers(&r(-1, -1, 1540, 870), &mon));
        assert!(!covers(&r(0, 0, 1536, 816), &mon));
    }

    #[test]
    fn want_logic() {
        assert!(!Eval::default().want());
        assert!(Eval { maximized: true, ..Default::default() }.want());
        assert!(Eval { overlap: true, ..Default::default() }.want());
        assert!(!Eval { overlap: true, suppressed: true, ..Default::default() }.want());
        assert!(!Eval { maximized: true, hold: true, ..Default::default() }.want());
    }
}
