# Architecture

System design for Taskbar Manager. Covers the process model, module layout, the M1 visibility engine in detail, planned subsystems, state on disk, and the failure model.

- Implemented today: M0 (probe) and M1 (visibility engine + CLI).
- Planned: tray engine (M2), app shell (M3), look/transparency (M4), style DLL (M5), hardening (M6). Planned parts are marked *planned* and summarized here, detailed in [roadmap.md](roadmap.md).

## 1. Goals and non-goals

### Goals

| Goal | Target |
| --- | --- |
| Footprint | Idle working set 2.5–4 MB (fail > 4 MB); panel open ≤ 10 MB peak (fail > 12 MB) |
| CPU | 0% idle, fewer than 5 wakeups/minute, event-driven |
| Latency | Cold start ≤ 150 ms; panel open ≤ 10 ms warm / ≤ 25 ms cold; apply ≤ 3 ms |
| Size | Single exe ≤ 1.6 MB; optional style DLL ≤ 300 KB |
| Resources | < 40 GDI objects, < 100 handles |
| Privilege | `HKCU` only; never requires administrator |
| Safety | Every transient change has a marker or backup and is restored automatically |
| UI | Adwaita-style boxed-list panel, light and dark, pure Win32 + GDI |

### Non-goals

- No kernel driver, service, or shell extension.
- No in-process injection into explorer from the core binary. Only the opt-in style DLL (M5) is ever loaded into explorer, and only while the user has styling enabled.
- No cross-platform support. Target is Windows 11 (validated on 26H2, build 26300).
- No network access, no telemetry, no auto-update.
- No Win10 legacy tray (`IconStreams`) support or migration.

## 2. System context and process model

```mermaid
flowchart LR
    User[User] --> CLI["taskbar-manager.exe (CLI mode)"]
    User --> Panel["taskbar-manager.exe (panel + tray icon, planned M3)"]
    CLI -->|"ABM_SETSTATE / ShowWindow / StuckRects3"| Explorer["explorer.exe (Shell_TrayWnd)"]
    Panel -->|"commands, IPC"| Daemon["taskbar-manager.exe (daemon: smart, look, tray guard)"]
    Daemon -->|"WinEvent hooks OUTOFCONTEXT"| Win32["Win32 events"]
    Daemon -->|"ABM_SETSTATE"| Explorer
    Daemon -->|"RegNotifyChangeKeyValue (planned M2)"| Registry["HKCU\\Control Panel\\NotifyIconSettings"]
    StyleDLL["tbm_style_dll.dll (opt-in, planned M5)"] -.->|"XAML diagnostics, only while enabled"| Explorer
```

- **One binary, two roles.** `taskbar-manager.exe` is a GUI-subsystem executable. With arguments it behaves as a CLI and attaches to the parent console; with `smart on` it becomes a background daemon that owns a hidden message-only-style window (`TbmDaemonWnd`). The future panel/tray icon (M3) runs in the same process as the daemon, so the steady-state footprint is one process.
- **No admin.** Everything runs as the logged-in user and only touches `HKCU` and `%APPDATA%`.
- **Independent processes per feature.** The style DLL (M5) is a separate cdylib loaded into explorer only while enabled; the core process stays clean.
- **Crash safety is file-based.** In-memory state that must be undone on exit has an on-disk marker so a crash, kill, or power loss is recoverable on next run.

### Crate / binary boundaries

| Crate | Artifact | Role |
| --- | --- | --- |
| `crates/common` | lib | Shared constants: app identity, config paths, marker names, snapshot limit |
| `crates/app` | `taskbar-manager.exe` | CLI, engine, daemon, (planned) UI and tray icon |
| `crates/style-dll` | `tbm_style_dll.dll` | Opt-in XAML styling DLL (stub until M5) |
| `tools/probe` | `probe.exe` | M0 capability probe, not shipped |

## 3. Module map

### Implemented (M1, commit `b367501`)

```text
crates/app/src/
├── main.rs                  # windows_subsystem, flushes stdio, exit code
├── app.rs                   # run(), dispatch, command handlers, output formatting
├── cli.rs                   # Command / SmartCmd enums, parse(), HELP, unit tests
├── win/
│   ├── mod.rs               # wide()/from_wide() UTF-16 helpers
│   ├── hwnd.rs              # class_name, rect, monitor_rect, all_taskbars, primary
│   ├── msg.rs               # custom messages, bit flags, daemon class name, TaskbarCreated
│   ├── reg.rs               # RAII Key: open/open_rw/get_bytes/set_bytes
│   ├── winevent.rs          # Hook RAII wrapper over SetWinEventHook/UnhookWinEvent
│   └── process.rs           # EcoQoS power throttling, low memory priority, WS trim
└── engine/
    ├── mod.rs
    ├── state.rs             # data_dir(), read/write/delete_marker, write_backup
    └── visibility/
        ├── mod.rs
        ├── autohide.rs      # is_enabled / set via ABM_GETSTATE / ABM_SETSTATE
        ├── hide.rs          # hide_all / show_all / recover_if_needed + hidden.flag
        ├── position.rs      # Edge, registry_edge, live_edge, set() with rollback
        └── smart.rs         # smart auto-hide daemon (see section 5.3)
```

### Planned

| Path | Milestone | Role |
| --- | --- | --- |
| `win/dpi.rs`, `win/timer.rs`, `win/hotkey.rs` | M3 | Per-monitor DPI helpers, coalescable timer, `RegisterHotKey` |
| `engine/tray_store.rs`, `tray_guard.rs`, `tray_snapshots.rs` | M2 | Tray icon store, change guard, snapshot ring |
| `engine/look.rs` | M4 | `SetWindowCompositionAttribute` styles, tint, dynamic states |
| `engine/style_host.rs` | M5 | Style DLL lifecycle: enable/disable, heartbeat, kill switch |
| `config.rs`, `ipc.rs`, `i18n.rs`, `log.rs`, `mem.rs` | M3 | `config.toml`, single-instance IPC, locale loading, ring-buffer log, memory helpers |
| `ui/{layout,paint,input,theme,widgets}.rs` | M3 | Adwaita panel (see [ui-design.md](ui-design.md)) |
| `crates/style-dll/src/*` | M5 | XAML diagnostics client, presets |
| `assets/app.ico`, `assets/locales/*.json` | M3/M6 | Icons and localizations |
| `tools/bench` | M6 | Footprint/latency benchmark and CI budget gates |

## 4. Win32 layer (`win/`)

Thin wrappers isolate `windows` crate 0.58 quirks so engine code stays readable.

| Module | API surface |
| --- | --- |
| `hwnd` | `FindWindowW`, `EnumWindows`, `GetClassNameW`, `GetWindowRect`, `MonitorFromWindow`, `GetMonitorInfoW`, `GetAncestor` |
| `msg` | `RegisterWindowMessageW("TaskbarCreated")`, custom messages, `PCWSTR` constants |
| `reg` | `RegOpenKeyExW`, `RegQueryValueExW`, `RegSetValueExW`, `RegCloseKey` (RAII `Drop`) |
| `winevent` | `SetWinEventHook(..., WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS)`, `UnhookWinEvent` (RAII `Drop`) |
| `process` | `SetProcessInformation(ProcessPowerThrottling, ProcessMemoryPriority)`, `SetProcessWorkingSetSize(-1, -1)` |
| engine direct | `SHAppBarMessage` (`ABM_GETSTATE`, `ABM_SETSTATE`, `ABM_GETTASKBARPOS`), `SHQueryUserNotificationState`, `ShowWindow`, `IsWindowVisible`, `IsZoomed`, `GetForegroundWindow`, `SendMessageTimeoutW`, `PostMessageW`, `SetTimer`/`KillTimer`, `RegisterClassW`, `CreateWindowExW`, `DestroyWindow`, `AttachConsole` |

Taskbar window discovery (`hwnd::all_taskbars`): the primary taskbar is `FindWindowW("Shell_TrayWnd")`; secondary taskbars are top-level windows of class `Shell_SecondaryTrayWnd` found via `EnumWindows`, deduplicated. All geometry is queried at runtime per window or monitor; nothing is hardcoded (the probe saw session metrics disagree with `ABM_GETTASKBARPOS`).

## 5. Visibility engine (M1)

### 5.1 Auto-hide (`autohide.rs`)

- `is_enabled()` — `SHAppBarMessage(ABM_GETSTATE) & ABS_AUTOHIDE`.
- `set(enable)` — no-op if already in the requested state. Otherwise sends `ABM_SETSTATE` with `lParam = ABS_AUTOHIDE` (enable) or `ABS_ALWAYSONTOP` (disable), then reads state back via `ABM_GETSTATE`. If the read-back disagrees, returns `auto-hide change to <state> did not stick (reads <state>)`.
- Registry `StuckRects3\Settings` byte 8 lags behind `ABM_SETSTATE` and is never used for auto-hide state, only read by the probe.

### 5.2 Hide / show (`hide.rs`)

- `hide_all()` — requires at least one taskbar window, calls `ShowWindow(SW_HIDE)` on every taskbar, writes marker `hidden.flag` containing `hidden`. Returns the count hidden.
- `show_all()` — `ShowWindow(SW_SHOW)` on every taskbar, deletes `hidden.flag`.
- `recover_if_needed()` — if `hidden.flag` exists, shows every taskbar and deletes the marker; returns whether a recovery happened. Called at the start of `smart on`.

### 5.3 Smart auto-hide daemon (`smart.rs`)

Design: **toggle native auto-hide** based on the foreground window instead of moving or hiding the taskbar. Native auto-hide gives correct reveal-on-hover, Start-menu, and fullscreen behaviour for free; the daemon only decides when it should be on.

#### Daemon window and message protocol

The daemon owns a hidden top-level window (class `TbmDaemonWnd`, `WS_POPUP`, `WS_EX_TOOLWINDOW`, no title). Besides shell broadcast messages it receives internal commands:

| Message | Value | Direction | Meaning |
| --- | --- | --- | --- |
| `TBM_MSG_ARM` | `WM_APP + 1` (`0x8001`) | hook → window | Something changed; arm the 120 ms debounce timer if not already armed |
| `TBM_MSG_QUERY` | `WM_APP + 2` (`0x8002`) | CLI → window | Synchronous query (`SendMessageTimeoutW`, 500 ms) returning the state bitmask |
| `TaskbarCreated` | registered `0xC0C9` | shell broadcast | Explorer restarted / taskbar recreated: refresh resting rects and re-evaluate |
| `WM_TIMER` (id 1) | — | window | Debounce elapsed: kill timer, run `evaluate` |
| `WM_CLOSE` | — | CLI `smart off` | Restore original auto-hide, delete `smart.flag`, destroy window, quit loop |
| `WM_QUERYENDSESSION` | — | system | Return 1 (allow shutdown) |
| `WM_ENDSESSION` | — | system | If `wParam != 0`: restore original auto-hide and delete marker |

State bitmask returned by `TBM_MSG_QUERY`:

| Bit | Flag | Meaning |
| --- | --- | --- |
| 1 | `BIT_RUNNING` | Daemon is alive |
| 2 | `BIT_ENABLED` | Smart mode is active |
| 4 | `BIT_FORCED` | Auto-hide is currently on because of smart mode |
| 8 | `BIT_MAXIMIZED` | Last evaluation: foreground window is maximized |
| 16 | `BIT_OVERLAP` | Last evaluation: foreground window intersects a resting taskbar |
| 32 | `BIT_SUPPRESSED` | Last evaluation: fullscreen/presentation suppressed |
| 64 | `BIT_HOLD` | Last evaluation: transient shell UI (Start, Task View) holds the state |

#### Event → decision pipeline

```mermaid
sequenceDiagram
    participant OS as Win32 / user input
    participant Hook as WinEvent callbacks
    participant Wnd as TbmDaemonWnd
    participant Eval as evaluate()
    participant AB as ABM_SETSTATE
    OS->>Hook: EVENT_SYSTEM_FOREGROUND or EVENT_OBJECT_LOCATIONCHANGE (foreground root)
    Hook->>Wnd: PostMessage(TBM_MSG_ARM)
    Wnd->>Wnd: SetTimer(120 ms) if not armed
    Note over Wnd: further events coalesce into the armed timer
    Wnd->>Eval: WM_TIMER
    Eval->>OS: ABM_GETSTATE, GetForegroundWindow, class, rect, monitor, QUNS
    Eval->>AB: set(true) only when want && !auto && !external_guard
    Eval->>AB: set(false) only when previously forced and !want
```

- **Hooks** (out-of-context, skip own process):
  - `EVENT_SYSTEM_FOREGROUND` → `TBM_MSG_ARM` unconditionally.
  - `EVENT_OBJECT_LOCATIONCHANGE` → only for `id_object == 0 && id_child == 0`, non-null `hwnd`, and only when `hwnd == GetForegroundWindow()` or `GetAncestor(hwnd, GA_ROOT) == foreground`. This filters the flood of child/layout events and only reacts to the foreground window moving/resizing.
- **Coalescing**: every event becomes one `PostMessage`; the timer is armed once and fires `DEBOUNCE_MS = 120` ms after the first event of a burst. The timer is killed after each evaluation — there is no periodic timer at idle.
- **Resting rects**: `st.resting` caches taskbar rects while auto-hide is off (when the rects are the true resting position). If auto-hide is already on (user's own setting), `evaluate` does not overwrite the cache. `TaskbarCreated` refreshes the cache.

#### Classification of the foreground window (`classify`)

Evaluated in order; the first matching rule wins:

| Order | Condition | Result |
| --- | --- | --- |
| 0 | No foreground window | all false |
| 1 | Class in `Windows.UI.Core.CoreWindow`, `MultitaskingViewFrame`, `ForegroundStaging` | `hold = true` (Start menu, Task View, shell transitions) |
| 2 | Class in `Progman`, `WorkerW`, `Shell_TrayWnd`, `Shell_SecondaryTrayWnd`, `Windows.UI.Composition.DesktopWindowContentBridge`, `ApplicationManager_DesktopShellWindow`, `SysListView32` | all false (desktop / taskbar itself never triggers) |
| 3 | `SHQueryUserNotificationState` in `QUNS_BUSY (2)`, `QUNS_RUNNING_D3D_FULL_SCREEN (3)`, `QUNS_PRESENTATION_MODE (4)` **or** foreground rect covers its monitor rect | `suppressed = true` |
| 4 | Otherwise | `maximized = IsZoomed(fg)`; `overlap = any resting taskbar rect intersects fg rect` |

`want = !hold && !suppressed && (maximized || overlap)`.

#### Apply rules (`evaluate`)

State: `original_autohide` (captured at start), `forced` (we turned auto-hide on), `external_guard` (user turned it off externally), `resting`, `last`.

1. Read `auto = ABM_GETSTATE & ABS_AUTOHIDE`.
2. If `forced && !auto`: the user turned auto-hide off while we had forced it → `forced = false`, `external_guard = true`.
3. If `!auto`: refresh `resting` rects.
4. Classify foreground → `last`.
5. If `last.hold`: return without changing anything (keep whatever state exists).
6. If `last.want()`:
   - If `!auto && !external_guard`: `autohide::set(true)`; on success `forced = true`.
7. Else (`!want`):
   - `external_guard = false`.
   - If `forced`: `autohide::set(false)`; `forced = false`.

Never disables auto-hide the user enabled themselves: `forced` is only set after the daemon itself enabled auto-hide. `original_autohide` is restored on clean shutdown only if `forced` is still true.

#### Crash marker and recovery

- On start: `smart.flag` is written with `1` if auto-hide was on, `0` if off — the pre-smart state.
- On start, before writing: `recover_if_needed()` for `hidden.flag`, and if `smart.flag` exists the recorded auto-hide state is restored, the marker deleted, and `recovered: restored auto-hide to <state> from a previous run` is printed.
- On clean stop (`WM_CLOSE`, `WM_ENDSESSION`): restore `original_autohide` if forced, delete `smart.flag`.
- On crash/kill: `smart.flag` survives; the next `smart on` restores the pre-smart auto-hide. The taskbar remains usable in the meantime (auto-hide is a native Windows state).

#### Lifecycle

| Step | Behaviour |
| --- | --- |
| `smart on` | Fails if a `TbmDaemonWnd` already exists (`smart auto-hide is already running`). Runs recovery, writes marker, creates window, installs hooks, applies `optimize_background()` + `trim_working_set()`, runs an initial evaluate, prints `smart auto-hide: running (original auto-hide: <on/off>); run \`smart off\` to stop`, enters `GetMessageW` loop. |
| `smart off` | `PostMessage(WM_CLOSE)`, polls for window destruction 100 × 20 ms. Prints `smart auto-hide: stopped` or `not running`. Error `smart auto-hide did not stop in time` if the window persists. |
| `smart` / `smart status` | `FindWindowW` the daemon class; if present sends `TBM_MSG_QUERY` with timeout. No window → `smart: off`. Timeout → `smart: running (no response)`. |
| Login/sleep | `WM_QUERYENDSESSION` allows shutdown; `WM_ENDSESSION` restores and cleans up. |

### 5.4 Position (`position.rs`)

- `Edge`: `Left=0`, `Top=1`, `Right=2`, `Bottom=3`, matching the `StuckRects3\Settings` dword and `APPBARDATA.uEdge`.
- `registry_edge()` reads `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StuckRects3\Settings` and returns the dword at byte offset 12.
- `live_edge()` reads `SHAppBarMessage(ABM_GETTASKBARPOS).uEdge`.
- `set(edge)` protocol:
  1. Open `StuckRects3` read/write; read `Settings` (require ≥ 16 bytes).
  2. If registry edge and live edge both already equal `edge` → `position already <edge>`.
  3. Write the original blob to `%APPDATA%\TaskbarManager\stuckrects3.bak`.
  4. Rewrite dword at offset 12; `RegSetValueExW`; broadcast `WM_SETTINGCHANGE` with `"ShellState"` (`SendMessageTimeoutW`, `SMTO_ABORTIFHUNG`, 500 ms) to `HWND_BROADCAST` and the primary tray window.
  5. Poll `live_edge()` 16 × 50 ms. If it matches → `position set to <edge>`.
  6. Otherwise restore the original bytes, notify again, and return `explorer did not move the taskbar live; registry restored to <previous>`.

**Known limitation:** step 5 never succeeds on Windows 11 26H2 — explorer does not pick up an edge change from registry + `WM_SETTINGCHANGE` alone. The write is therefore always rolled back on this build; the command is safe but non-functional for live moves. Read paths and the backup/verify/rollback machinery are complete. See [findings.md](findings.md) and the open item in [roadmap.md](roadmap.md).

## 6. State on disk and registry

### Files (`%APPDATA%\TaskbarManager`, fallback `%TEMP%\TaskbarManager`)

| File | Written by | Content | Removed by |
| --- | --- | --- | --- |
| `hidden.flag` | `hide` | `hidden` | `show`, `smart on` recovery |
| `smart.flag` | `smart on` | `1` (auto-hide was on) or `0` (off) | `smart off` / session end / next `smart on` recovery |
| `stuckrects3.bak` | `position <edge>` before write | original 48-byte `StuckRects3\Settings` blob | overwritten on next set; kept as user reference backup |
| `config.toml` *(planned M3)* | panel / CLI | user settings | — |
| `snapshots/` *(planned M2)* | tray engine | up to `MAX_SNAPSHOTS` (30) tray state snapshots | ring rotation |

### Registry

| Key / value | Access | Purpose |
| --- | --- | --- |
| `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StuckRects3` → `Settings` | read (all), write (position only, backup first) | taskbar edge; byte 8 auto-hide bit is read by the probe only |
| `HKCU\Control Panel\NotifyIconSettings` (root values + subkeys + `UIOrderList`) | read/write *(planned M2)* | tray icon order and promoted state; validated in M0 |
| Win10 `IconStreams` | **never touched** | invariant |

## 7. Low-footprint strategy

- **Release profile**: `opt-level = "z"`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = true`. M1 binary: 166,912 bytes.
- **Minimal deps**: only `windows` (feature-gated). Hand-rolled CLI parser (no `clap`), no GUI framework (no `egui`/`slint`), no `tokio`.
- **Zero idle polling**: all reactions come from WinEvent hooks, window messages, and registry notifications (M2). The 120 ms debounce timer only exists while events are streaming.
- **Background optimization**: `SetProcessInformation` with `PROCESS_POWER_THROTTLING_EXECUTION_SPEED` (EcoQoS) and `MEMORY_PRIORITY_LOW`; `SetProcessWorkingSetSize(-1, -1)` after init (and after panel close in M3).
- **Lazy UI (M3)**: panel window and back buffer are created on open and freed on close; layout/paint/hit-testing share one layout pass.
- **Measured M1 daemon**: 744 KB working set, 1,408 KB private, 4 threads, 136 handles. Handles exceed the < 100 target and are an open item — likely per-thread WinEvent hook/desktop state created by the hooks (M6 optimization).

## 8. Planned subsystems

### 8.1 Tray engine (M2)

- **Store** (`tray_store`, planned): read `HKCU\Control Panel\NotifyIconSettings` subkeys and the root `UIOrderList` (`REG_BINARY`, N × little-endian `u64` subkey names; validated 128/128 in M0). Never touches `IconStreams`.
- **Modes**: Full (all icons in tray), Custom (per-app rules), Compact (only selected/promoted icons).
- **Rules**: per-app promote/hide keyed by executable path / `IconGuid`; wildcard exclusions.
- **Reorder**: write `UIOrderList` with backup-then-write + read-back verification; UI drag-and-drop in the panel.
- **Snapshots**: ring of up to 30 tray state snapshots for undo/restore.
- **Guard** (`tray_guard`): dedicated thread using `RegNotifyChangeKeyValue` (no polling), 400 ms debounce, re-applies desired state on external change; loop-safe (stops re-applying if the write causes its own notification).
- **Explorer restart**: detect `TaskbarCreated`; reapply after explorer restart with 30 s cooldown to avoid restart loops; confirm at most once.

### 8.2 App shell (M3)

Tray icon + context menu (`Shell_NotifyIcon`), GDI panel implementing the Adwaita UI in [ui-design.md](ui-design.md), global hotkeys (`RegisterHotKey`), `config.toml` via `serde`/`toml`, single-instance IPC (hidden window + `WM_COPYDATA`/custom message), autostart (`HKCU\...\Run`), installer, i18n scaffold (JSON locale files, `i18n.rs`). The panel and daemon live in one process.

### 8.3 Look / transparency (M4)

`SetWindowCompositionAttribute` (`user32`, resolved via `GetProcAddress`) with `ACCENT_POLICY` on taskbar window handles — out-of-process, no injection. Five styles: Clear, Blur, Acrylic, Opaque, Normal. User tint color + opacity. Six dynamic states driven by the existing event pipeline: maximized window, Start open, Search open, Task View, battery saver, fullscreen. State is memory-only with markers and restore on exit/crash. Probe verified `--look` acrylic applies and restores cleanly.

### 8.4 Style DLL (M5)

Opt-in XAML restyling following the Windhawk Taskbar Styler approach: `tbm_style_dll` loaded into explorer only while the user has styling enabled. Safety rules: off by default; single XAML diagnostics consumer (report busy if another holds it); kill-switch named event; auto-disable on Windows build change; heartbeat from host; unload on disable; re-apply after explorer restart. Presets in DLL; full rules in [safety.md](safety.md).

## 9. Failure and recovery matrix

| Failure | Impact | Mitigation | Recovery |
| --- | --- | --- | --- |
| Daemon crashes while auto-hide forced | Taskbar stays in native auto-hide | `smart.flag` holds pre-smart state; taskbar remains usable | Next `smart on` restores `smart.flag` state; user can toggle auto-hide in Settings |
| CLI crashes/terminated after `hide` | Taskbar hidden | `hidden.flag` written before/with hide; no process needed to restore | Run `show`, or `smart on` recovers automatically; `status` reports `hidden_marker: yes` |
| `hide` with no taskbar window | Error, no marker | Guard returns `no taskbar window found` before touching state | — |
| User disables auto-hide in Settings while daemon forced it | `forced` would fight the user | `evaluate` sees `forced && !auto` → drops force, sets `external_guard` until next `want=false` | Automatic |
| Foreground is Start / Task View / shell transition | Wrong hide state | `hold` rule returns early keeping current state | Automatic |
| Fullscreen game/video/presentation | Taskbar must not be auto-hidden/unhidden by us | QUNS states 2/3/4 or geometry covering monitor → `suppressed` | Automatic |
| Explorer restarts | Cached resting rects stale; taskbar recreated | `TaskbarCreated` broadcast refreshes rects and re-evaluates | Automatic |
| `ABM_SETSTATE` does not stick | Inconsistent state | Read-back check in `autohide::set` returns error; `forced` only set on success | User sees error |
| `StuckRects3` write not applied / wrong size | Taskbar moves or registry corrupt | Size check before write; backup before write; poll live edge; rollback original on failure | Automatic rollback; backup retained |
| Session ends (logoff/shutdown) while forced | Auto-hide left on | `WM_ENDSESSION` → `shutdown()` restores and deletes marker | Automatic |
| WinEvent hooks fail to install | Smart mode unresponsive to some events | Warning printed; message loop still processes `TaskbarCreated`/query; user can still toggle | Restart daemon |
| Corrupt/unknown `smart.flag` content | Wrong restore | Non-`1` treated as `0` (auto-hide off) | Manual `autohide on` |
| `%APPDATA%` unavailable | Markers not written | Falls back to `%TEMP%\TaskbarManager`; marker write failures ignored | — |

Style DLL and tray guard rows are *planned* (M2/M5) and specified in [safety.md](safety.md).

## 10. Verification strategy

- **Unit tests** (`cargo test`): CLI parsing (6 tests), geometry `intersects`/`covers`/`touching_edges_do_not_overlap`, `covers_requires_full_screen`, `Eval::want` truth table (9 total, all passing).
- **Live verification on this machine** (M1): `autohide on/off` read-back, `hide`/`show` incl. crash recovery, smart daemon scenarios via test windows — overlap, maximized, fullscreen (`QUNS` + geometry), Start/Task View hold, external override, forced kill recovery, clean stop, `smart status` bits, `position` read and safe failed set.
- **Probe** (`tools/probe`): re-validates OS assumptions (tray store format, WCA export, XAML host, StuckRects layout) on any new Windows build; feature-gate anything undocumented.
- **Budgets** (`tools/bench`, M6): working set, private bytes, GDI/handle counts, wakeups, open/apply latency in CI with fail thresholds from the budget table.
- **Soak**: 72 h idle + event storm (M6).

## 11. Known limitations and open items

| Item | Detail | Target |
| --- | --- | --- |
| Position live change | Registry + `WM_SETTINGCHANGE` does not move the taskbar on 26H2; command rolls back safely | Investigate alternative mechanism; keep as feature-gated with fallback |
| Handle count | Daemon holds 136 handles vs < 100 budget | Profile handles, reduce in M6 |
| Thread count | Daemon shows 4 threads (main + runtime/OS) | Confirm no extra owned threads after M2 guard thread work |
| `IsPromoted` counts | Probe counted 0 promoted icons in sample; promote write path unproven until M2 | Verify in M2 with backup/restore |
| Position of taskbar rects | Session metrics (1536×864) disagreed with `ABM_GETTASKBARPOS` (1920×1080) in probe environment | Always query live geometry; never cache across display changes (cache refreshes on `TaskbarCreated` only today — revisit for display change events) |
| Style DLL | Stub only | M5 |
