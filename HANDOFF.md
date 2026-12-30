# Taskbar Manager — M1 handoff

Read this first. Everything needed to start M1 without the previous chat.

## State

- Workspace: `C:\Users\nirma\Documents\Codex\2026-12-20\wh`
- Remote: `https://github.com/nirmal-chhetri/taskbar.git` (branch `main`, public)
- Commit `2a6dea3` "chore: scaffold workspace and add M0 capability probe" — **not pushed yet**. Confirm with user before any push. No `gh` CLI on this machine (plain git + GCM).
- **M1 implemented in working tree (uncommitted as of this writing)** — visibility engine + CLI in `crates/app/src/` (`main.rs`, `app.rs`, `cli.rs`, `win/{hwnd,msg,process,reg,winevent}.rs`, `engine/{state,visibility/{autohide,hide,position,smart}}.rs`). Release exe 167 KB, 0 warnings.
  - CLI: `status`, `hide`, `show`, `autohide [on|off]`, `smart [on|off|status]`, `position [left|top|right|bottom]`, `help`. Output via pipe (`exe status | cat`) since the exe is GUI-subsystem and calls `AttachConsole(ATTACH_PARENT_PROCESS)`.
  - Verified on this machine: autohide on/off (ABM_SETSTATE, verified via ABM_GETSTATE; note StuckRects3 byte 8 is not updated immediately); hide/show via ShowWindow(SW_HIDE/SW_SHOW) on all taskbars with `hidden.flag` marker; smart daemon: WinEvent hooks (foreground + location change filtered to foreground), 120 ms coalesced timer, rules maximized/overlap vs cached resting taskbar rect, suppressed on fullscreen (QUNS_BUSY/D3D_FULL_SCREEN/PRESENTATION or window covering monitor), hold on Start/TaskView (`Windows.UI.Core.CoreWindow`, `MultitaskingViewFrame`, `ForegroundStaging`), ignored shell classes; `smart.flag` stores pre-smart autohide for crash restore (tested with Stop-Process -Force); `smart off` = WM_CLOSE, restores original. Idle footprint measured: 744 KB WS / 1.4 MB private, 4 threads, 136 handles (handle count over the <100 budget — revisit in M6). `smart on` also recovers `hidden.flag` and `smart.flag` left by a prior crash.
  - **Position limitation**: writing `StuckRects3\Settings` edge + broadcasting `WM_SETTINGCHANGE "ShellState"` does NOT move the taskbar live on 26H2. `position <edge>` writes, polls live edge ~800 ms, and on failure restores original bytes from backup (`%APPDATA%\TaskbarManager\stuckrects3.bak` = pre-change blob) and returns an error. `position` read-only works (registry + ABM_GETTASKBARPOS). Live position change needs a different (unknown) 26H2 mechanism — open item.
  - Handles/threads: 4 threads in daemon (one is main; investigate extras later).
- Workspace layout (what exists):
  - `Cargo.toml` — workspace, members `crates/common`, `crates/app`, `crates/style-dll`, `tools/probe`; `windows = "0.58"` workspace dep. Release profile: `opt-level="z"`, `lto="fat"`, `codegen-units=1`, `panic="abort"`, `strip=true`.
  - `crates/common` — constants only (`APP_NAME`, `APP_ID`, `CONFIG_DIR`, `CONFIG_FILE`, `SNAPSHOT_DIR`, `MAX_SNAPSHOTS=30`, `HIDDEN_MARKER`).
  - `crates/app` → binary `taskbar-manager.exe`, `#![windows_subsystem = "windows"]`, stub `main`.
  - `crates/style-dll` → cdylib `tbm_style_dll`, stub export only.
  - `tools/probe` → M0 probe, works, prints all fields below.
  - `outputs/`, `work/` — empty scratch dirs, untracked.
- Build: `export PATH="$USERPROFILE/.cargo/bin:$PATH"` in every bash call, then `cargo build --release` (25 s cold, clean, 0 warnings). Run probe: `./target/release/probe.exe` (add `--look` to briefly apply acrylic to the taskbar and restore).
- Toolchain: rustc/cargo 1.101.0 `stable-x86_64-pc-windows-msvc`; VS Build Tools 2026 + MSVC 14.51.36231 + SDK 10.0.26100.0 already installed. `winget` only at `/c/Users/nirma/AppData/Local/Microsoft/WindowsApps/winget.exe`.

## M0 probe facts (this machine: Windows 11 26H2, build 26300.10251, edition CoreSingleLanguage)

- `Shell_TrayWnd` present, 0 `Shell_SecondaryTrayWnd`; child `Windows.UI.Composition.DesktopWindowContentBridge` present (XAML host) → XAML styling is viable.
- Session reported 1536×864 @ 96 DPI; `ABM_GETTASKBARPOS` returned rect (0,1020,1920,1080), edge 3 (bottom). Do not hardcode sizes; always query per monitor/window.
- `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StuckRects3` value `Settings`: REG_BINARY 48 bytes. Byte 8 = `0x02` (auto-hide off; `0x03`/`0x02` toggle bit 0), dword at offset 12 = edge (0 left, 1 top, 2 right, 3 bottom). `StuckRects2` absent. `ABM_GETSTATE` = `0x0` (bit0 auto-hide, bit1 always-on-top) — agrees with registry.
- Tray store `HKCU\Control Panel\NotifyIconSettings`: root values `Version`, `MigrationStatus`, `UIOrderList`. **`UIOrderList` = REG_BINARY, N×8 bytes, each entry a little-endian u64 equal to a subkey name; verified 128 entries = 128 subkeys, all matched, all unique.** Subkeys hold `IconGuid`, `ExecutablePath`, `IconSnapshot` (sometimes a 4th value); `IsPromoted` DWORD exists on some. Never touch legacy Win10 `IconStreams`.
- `user32!SetWindowCompositionAttribute` is exported (resolved via GetProcAddress). `--look` path implemented but untested.
- `TaskbarCreated` message = `0xC0C9`. `SHQueryUserNotificationState` = 5 (normal, not fullscreen).
- Note: `windows` 0.58 API quirks — `HWND.0` is `*mut c_void`; registry enum fns return `WIN32_ERROR(pub u32)` (`.0 != 0`), `RegQueryValueExW`/`RegOpenKeyExW` return `Result`; `SHQueryUserNotificationState()` takes no args and returns `Result<QUERY_USER_NOTIFICATION_STATE>`; `RegEnumKeyExW` needs `PWSTR::null()` for lpclass; `RegOpenKeyExW` uloptions is plain `u32`.

## Product

Native Rust Windows 11 taskbar manager: extremely light (single-digit MB), clean, fast, Linux/Adwaita-style UI. Full scope (user expanded it):

1. **Visibility** — master toggle (hide/show taskbar), native auto-hide toggle, smart auto-hide (auto-hide when a window is maximized or overlaps the taskbar; reveal on edge hover / Start), taskbar position selector (left/top/right/bottom).
2. **Tray cleanup** — show-all-icons toggle, modes Full/Custom/Compact, per-app promote/hide rules, wildcard exclusions, drag-and-drop reorder (`UIOrderList`), 30-snapshot ring of tray states, guard (re-apply on external changes), safe explorer restart, CLI, autostart, installer, ~30 locales.
3. **Look (transparency)** — 5 styles Clear/Blur/Acrylic/Opaque/Normal via `SetWindowCompositionAttribute` + ACCENT_POLICY on taskbar hwnds (TranslucentTB technique, no injection), tint color + opacity, 6 dynamic states (maximized, Start open, Search open, Task View, battery saver, fullscreen).
4. **Style (XAML)** — optional opt-in `tbm_style_dll` loaded into explorer (Windhawk Taskbar Styler approach). Safety: off by default, loads only while enabled, single XAML diagnostics consumer (report busy if another holds it), kill-switch event, auto-disable on Windows build change, heartbeat, unload on disable, re-apply after explorer restart.

## Hard budgets (measure with `tools/bench` later; fail thresholds)

- Idle private WS 2.5–4 MB (fail >4); panel open ≤10 MB peak (fail >12); CPU 0% idle (<5 wakeups/min); cold start ≤150 ms; open ≤10 ms warm / ≤25 ms cold; apply ≤3 ms; binary ≤1.6 MB exe (+ ≤300 KB style DLL, fail >2 MB); <40 GDI objects, <100 handles.

## Tech decisions

- Pure Win32 via `windows` crate + GDI double-buffered popup (hidden until opened, back-buffer freed on close). **No** egui/slint/tao/clap/hotkey/tray crates. Minimal deps: `windows` (minimal features per crate), `serde`, `toml`, `serde_json`. Hand-rolled CLI parser, tiny ring-buffer logger, `RegisterHotKey`, `Shell_NotifyIcon` via windows crate.
- Low footprint: `SetProcessInformation(ProcessPowerThrottling, EXECUTION_SPEED)` EcoQoS, low memory priority, `SetProcessWorkingSetSize(-1,-1)` after init and after panel close; `SetWinEventHook(WINEVENT_OUTOFCONTEXT)` for `EVENT_SYSTEM_FOREGROUND` + `EVENT_OBJECT_LOCATIONCHANGE` (filter iconic and -32000 coords); one coalesced ~120 ms timer only while events stream (coalescable timer); zero polling at idle.
- Config: `%APPDATA%\TaskbarManager\config.toml` (serde/toml), snapshots in `snapshots/`, crash marker `hidden.flag`.
- Core process **never** injects, hooks in-context, or needs admin (HKCU only). Only the opt-in style DLL touches explorer.

## Planned final repo layout

```
crates/app/src/  main.rs app.rs config.rs cli.rs ipc.rs i18n.rs log.rs mem.rs
  win/     hwnd msg reg dpi timer hotkey winevent process
  engine/  visibility/{smart hide position displays} tray_store tray_guard tray_snapshots explorer look style_host
  ui/      layout paint input theme widgets
crates/style-dll/src/  xaml client + presets
crates/common/src/     shared feature flags, section layout
assets/                app.ico, locales/*.json
tools/bench/           private WS / wakeups / open latency measurement + CI budget gates
tools/probe/           M0 probe (exists)
```

## UI design (already approved visually; rebuild in GDI)

- Adwaita/libadwaita boxed-list preferences: group title 12px fg2 weight 500; rounded 12px cards with hairline row separators; switch 46×26 (knob 20); linked segmented controls; pill buttons; expander rows with rotating chevron; monochrome symbolic icons; accent light `#3584e4`, dark `#78aeed`; pill 3-way view switcher Visibility / Tray / Style. Light+dark themes.
- Reference mockup (inline Canvas HTML, on disk): `C:\Users\nirma\.qoder\app\chat-session-visualizations\bb250d91-3644-4f08-99ff-effdfe7cfe1f\visualizations\taskbar-manager-v4-full-7e2b.html` (also v3 `taskbar-manager-v3-adwaita-4f6a.html`).

## Roadmap

- **M0 done**: toolchain, scaffold, probe, first commit.
- **M1 done** (see State above for files, test results and the position limitation).
- **M2 — Tray engine**: tray_store (read subkeys + `UIOrderList` u64 array), modes Full/Custom/Compact, wildcard rules, reorder write (backup first, verify), 30-snapshot ring, `RegNotifyChangeKeyValue` guard thread (400 ms debounce, re-apply loop-safe), explorer restart handling (cooldown 30 s, confirm once), CLI subcommands.
- **M3 — App shell**: tray icon + menu (`Shell_NotifyIcon`), GDI panel rendering Adwaita UI, hotkeys, config.toml, IPC single-instance, autostart, installer, i18n scaffold.
- **M4 — Look**: 5 styles, tint/alpha, 6 dynamic states via WinEvents, restore on exit/crash.
- **M5 — Style DLL**: XAML diagnostics client, presets, all safety rules above.
- **M6 — Hardening**: 72 h soak, VM matrix, `tools/bench` + CI budget gates, ~30 locales, docs.

## Invariants (do not violate)

- Never modify Win10 `IconStreams`; HKCU only; backup registry values before any destructive write.
- Ephemeral states (hidden taskbar, look) are memory-only + crash marker; always recoverable.
- Undocumented behaviour is probed and feature-gated with a fallback.
- Layout is the single source of truth for paint, hit-test and focus in the panel.
- Confirm before pushing, force-pushing, or committing anything outside the workspace. Build clean, zero warnings.
