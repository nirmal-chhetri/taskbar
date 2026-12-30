use std::mem::size_of;
use std::thread::sleep;
use std::time::Duration;

use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_BINARY};
use windows::Win32::UI::Shell::{SHAppBarMessage, APPBARDATA, ABM_GETTASKBARPOS};
use windows::Win32::UI::WindowsAndMessaging::{
    SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE,
};

use crate::engine::state;
use crate::win::{hwnd, reg::Key};

const STUCK3: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StuckRects3";
const SETTINGS: &str = "Settings";
const EDGE_OFFSET: usize = 12;
const BACKUP_NAME: &str = "stuckrects3.bak";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edge {
    Left = 0,
    Top = 1,
    Right = 2,
    Bottom = 3,
}

impl Edge {
    pub fn from_u32(v: u32) -> Option<Edge> {
        match v {
            0 => Some(Edge::Left),
            1 => Some(Edge::Top),
            2 => Some(Edge::Right),
            3 => Some(Edge::Bottom),
            _ => None,
        }
    }

    pub fn parse(name: &str) -> Option<Edge> {
        match name {
            "left" => Some(Edge::Left),
            "top" => Some(Edge::Top),
            "right" => Some(Edge::Right),
            "bottom" => Some(Edge::Bottom),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Edge::Left => "left",
            Edge::Top => "top",
            Edge::Right => "right",
            Edge::Bottom => "bottom",
        }
    }
}

fn u32_at(buf: &[u8], offset: usize) -> Option<u32> {
    let b: [u8; 4] = buf.get(offset..offset + 4)?.try_into().ok()?;
    Some(u32::from_le_bytes(b))
}

pub fn registry_edge() -> Option<Edge> {
    let key = Key::open(HKEY_CURRENT_USER, STUCK3)?;
    let blob = key.get_bytes(SETTINGS)?;
    Edge::from_u32(u32_at(&blob, EDGE_OFFSET)?)
}

pub fn live_edge() -> Option<Edge> {
    unsafe {
        let mut abd = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            ..Default::default()
        };
        let ok = SHAppBarMessage(ABM_GETTASKBARPOS, &mut abd);
        if ok != 0 {
            Edge::from_u32(abd.uEdge)
        } else {
            None
        }
    }
}

fn notify_settings_change() {
    let text: Vec<u16> = "ShellState\0".encode_utf16().collect();
    unsafe {
        let mut res: usize = 0;
        let lp = LPARAM(text.as_ptr() as isize);
        let _ = SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            lp,
            SMTO_ABORTIFHUNG,
            500,
            Some(&mut res),
        );
        if let Some(bar) = hwnd::primary() {
            let _ = SendMessageTimeoutW(
                bar,
                WM_SETTINGCHANGE,
                WPARAM(0),
                lp,
                SMTO_ABORTIFHUNG,
                500,
                Some(&mut res),
            );
        }
    }
}

pub fn set(edge: Edge) -> Result<String, String> {
    let key = Key::open_rw(HKEY_CURRENT_USER, STUCK3)
        .ok_or_else(|| "cannot open StuckRects3 for writing".to_string())?;
    let original = key
        .get_bytes(SETTINGS)
        .ok_or_else(|| "StuckRects3\\Settings is missing".to_string())?;
    if original.len() < EDGE_OFFSET + 4 {
        return Err(format!("StuckRects3\\Settings has unexpected size {}", original.len()));
    }
    let current = Edge::from_u32(u32_at(&original, EDGE_OFFSET).unwrap_or(99));
    if current == Some(edge) && live_edge() == Some(edge) {
        return Ok(format!("position already {}", edge.name()));
    }
    state::write_backup(BACKUP_NAME, &original)?;
    let mut modified = original.clone();
    modified[EDGE_OFFSET..EDGE_OFFSET + 4].copy_from_slice(&(edge as u32).to_le_bytes());
    if !key.set_bytes(SETTINGS, REG_BINARY, &modified) {
        return Err("registry write to StuckRects3\\Settings failed".into());
    }
    notify_settings_change();
    let mut applied = false;
    for _ in 0..16 {
        sleep(Duration::from_millis(50));
        if live_edge() == Some(edge) {
            applied = true;
            break;
        }
    }
    if applied {
        Ok(format!("position set to {}", edge.name()))
    } else {
        let _ = key.set_bytes(SETTINGS, REG_BINARY, &original);
        notify_settings_change();
        Err(format!(
            "explorer did not move the taskbar live; registry restored to {}",
            current.map(|e| e.name()).unwrap_or("original")
        ))
    }
}
