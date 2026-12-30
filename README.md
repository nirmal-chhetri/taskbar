# Taskbar Manager

Lightweight native Windows 11 taskbar control: visibility (auto-hide, smart auto-hide, hide-for-now), tray cleanup with snapshots, taskbar transparency, and optional XAML styling. Pure Win32 + GDI in Rust, built for a single-digit MB footprint.

Status: M0 (workspace scaffold + capability probe).

## Layout

- `crates/common` — shared constants
- `crates/app` — the `taskbar-manager.exe` binary
- `crates/style-dll` — optional XAML styling plugin (cdylib)
- `tools/probe` — M0 capability probe for the current Windows build

## Build

```
cargo build --release
cargo run -p probe
```
