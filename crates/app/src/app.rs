use crate::cli::{self, Command, SmartCmd};
use crate::engine::visibility::position::Edge;
use crate::engine::visibility::{autohide, hide, position, smart};
use crate::win::{hwnd, msg};
use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;

pub fn run() -> i32 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.is_empty() {
        unsafe {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
    match cli::parse(&args) {
        Ok(cmd) => dispatch(cmd),
        Err(e) => {
            println!("error: {e}");
            println!();
            println!("{}", cli::HELP);
            2
        }
    }
}

fn dispatch(cmd: Command) -> i32 {
    match cmd {
        Command::Help => {
            println!("{}", cli::HELP);
            0
        }
        Command::Status => cmd_status(),
        Command::Hide => cmd_hide(),
        Command::Show => cmd_show(),
        Command::Autohide(v) => cmd_autohide(v),
        Command::Smart(c) => cmd_smart(c),
        Command::Position(e) => cmd_position(e),
    }
}

fn cmd_status() -> i32 {
    let bars = hwnd::all_taskbars();
    println!("taskbars: {}", bars.len());
    for h in &bars {
        let cls = hwnd::class_name(*h);
        let vis = unsafe { IsWindowVisible(*h).as_bool() };
        let rc = hwnd::rect(*h).unwrap_or_default();
        println!(
            "  hwnd=0x{:x} class={cls} visible={} rect=({}, {}, {}, {})",
            h.0 as isize,
            if vis { "yes" } else { "no" },
            rc.left,
            rc.top,
            rc.right,
            rc.bottom
        );
    }
    println!("autohide: {}", autohide::on_off(autohide::is_enabled()));
    let reg = position::registry_edge().map(|e| e.name()).unwrap_or("unknown");
    let live = position::live_edge().map(|e| e.name()).unwrap_or("unknown");
    println!("position: registry={reg} live={live}");
    println!(
        "hidden_marker: {}",
        if hide::is_marked() {
            "yes (run `show` to restore)"
        } else {
            "no"
        }
    );
    match smart::daemon_hwnd() {
        None => println!("smart: off"),
        Some(_) => match smart::query() {
            None => println!("smart: running (no response)"),
            Some(bits) => {
                println!("smart: running");
                println!("  enabled: {}", yesno(bits & msg::BIT_ENABLED != 0));
                println!("  forced_autohide: {}", yesno(bits & msg::BIT_FORCED != 0));
                println!("  maximized: {}", yesno(bits & msg::BIT_MAXIMIZED != 0));
                println!("  overlap: {}", yesno(bits & msg::BIT_OVERLAP != 0));
                println!("  suppressed: {}", yesno(bits & msg::BIT_SUPPRESSED != 0));
                println!("  hold: {}", yesno(bits & msg::BIT_HOLD != 0));
            }
        },
    }
    0
}

fn cmd_hide() -> i32 {
    match hide::hide_all() {
        Ok(n) => {
            println!("taskbar hidden ({n} window(s)); run `show` to restore");
            0
        }
        Err(e) => {
            println!("error: {e}");
            1
        }
    }
}

fn cmd_show() -> i32 {
    match hide::show_all() {
        Ok(n) => {
            println!("taskbar shown ({n} window(s)); marker cleared");
            0
        }
        Err(e) => {
            println!("error: {e}");
            1
        }
    }
}

fn cmd_autohide(arg: Option<bool>) -> i32 {
    match arg {
        None => {
            println!("autohide: {}", autohide::on_off(autohide::is_enabled()));
            0
        }
        Some(want) => match autohide::set(want) {
            Ok(()) => {
                println!("autohide: {}", autohide::on_off(autohide::is_enabled()));
                0
            }
            Err(e) => {
                println!("error: {e}");
                1
            }
        },
    }
}

fn cmd_smart(cmd: SmartCmd) -> i32 {
    match cmd {
        SmartCmd::On => match smart::run_daemon() {
            Ok(()) => 0,
            Err(e) => {
                println!("error: {e}");
                1
            }
        },
        SmartCmd::Off => match smart::stop() {
            Ok(true) => {
                println!("smart auto-hide: stopped");
                0
            }
            Ok(false) => {
                println!("smart auto-hide: not running");
                0
            }
            Err(e) => {
                println!("error: {e}");
                1
            }
        },
        SmartCmd::Status => match smart::daemon_hwnd() {
            None => {
                println!("smart: off");
                0
            }
            Some(_) => match smart::query() {
                None => {
                    println!("smart: running (no response)");
                    0
                }
                Some(bits) => {
                    println!("smart: running");
                    println!("  enabled: {}", yesno(bits & msg::BIT_ENABLED != 0));
                    println!("  forced_autohide: {}", yesno(bits & msg::BIT_FORCED != 0));
                    println!("  maximized: {}", yesno(bits & msg::BIT_MAXIMIZED != 0));
                    println!("  overlap: {}", yesno(bits & msg::BIT_OVERLAP != 0));
                    println!("  suppressed: {}", yesno(bits & msg::BIT_SUPPRESSED != 0));
                    println!("  hold: {}", yesno(bits & msg::BIT_HOLD != 0));
                    0
                }
            },
        },
    }
}

fn cmd_position(edge: Option<Edge>) -> i32 {
    match edge {
        None => {
            let reg = position::registry_edge().map(|e| e.name()).unwrap_or("unknown");
            let live = position::live_edge().map(|e| e.name()).unwrap_or("unknown");
            println!("position: {reg} (live: {live})");
            0
        }
        Some(e) => match position::set(e) {
            Ok(msg) => {
                println!("{msg}");
                0
            }
            Err(err) => {
                println!("error: {err}");
                1
            }
        },
    }
}

fn yesno(v: bool) -> &'static str {
    if v {
        "yes"
    } else {
        "no"
    }
}
