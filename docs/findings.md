# Environment Findings

Empirical findings from probing and testing Taskbar Manager on the development machine. These are the source data behind design decisions; re-run `tools/probe` on any new Windows build before trusting them.

## Test environment

| Item | Value |
| --- | --- |
| OS | Windows 11 26H2, build 26300.10251 |
| Edition | CoreSingleLanguage |
| Session metrics (probe) | 1536 × 864 @ 96 DPI |
| Toolchain | rustc/cargo 1.101.0, `stable-x86_64-pc-windows-msvc`; VS Build Tools 2026, MSVC 14.51.36231, Windows SDK 10.0.26100.0 |
| Shell | Windows Explorer (Windows 11 taskbar) |

## M0 probe results

### Taskbar windows

| Item | Result |
| --- | --- |
| `Shell_TrayWnd` | Present (1 instance) |
| `Shell_SecondaryTrayWnd` | None (single monitor) |
| XAML content host | Child `Windows.UI.Composition.DesktopWindowContentBridge` present → XAML styling is viable |
| `ABM_GETTASKBARPOS` | Rect `(0, 1020, 1920, 1080)`, `uEdge = 3` (bottom) |

**Quirk:** session metrics reported 1536 × 864 @ 96 DPI while `ABM_GETTASKBARPOS` returned a 1920-wide rect. Conclusion: never hardcode screen or taskbar dimensions; always query per monitor/window. The rect value from the API is what the shell reports as authoritative for the taskbar position.

### `StuckRects3\Settings`

| Item | Result |
| --- | --- |
| Key | `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StuckRects3`, value `Settings` |
| Type / size | `REG_BINARY`, 48 bytes |
| Observed blob (baseline, bottom) | `30 00 00 00 fe ff ff ff 02 00 00 00 03 00 00 00 3c 00 00 00 3c 00 00 00 00 00 00 00 fc 03 00 00 80 07 00 00 38 04 00 00 78 00 00 00 01 00 00 00` |
| Byte 8 | `0x02` auto-hide off; `0x03` = auto-hide bit 0 set |
| Dword at offset 12 | Edge: `0` left, `1` top, `2` right, `3` bottom |
| `StuckRects2` | Absent |

**Evidence:** the baseline blob above equals the live bytes re-read by the probe after a round-trip and the copy saved to `stuckrects3.bak` after a failed position attempt (backup bytes matched live probe bytes; edge restored to bottom).

**Auto-hide lag:** after `ABM_SETSTATE` toggles auto-hide, byte 8 in `StuckRects3\Settings` is not updated immediately. Auto-hide state must be read with `ABM_GETSTATE`, not from the registry.

### AppBar (`SHAppBarMessage`)

| Message | Result |
| --- | --- |
| `ABM_GETSTATE` | `0x0` when auto-hide off; bit 0 (`ABS_AUTOHIDE`) = auto-hide, bit 1 (`ABS_ALWAYSONTOP`) = always on top |
| `ABM_SETSTATE` | `lParam = ABS_AUTOHIDE (1)` enables auto-hide; `lParam = ABS_ALWAYSONTOP (2)` disables it. Read-back via `ABM_GETSTATE` agreed with the requested state in all tests. |

### Tray icon store (`NotifyIconSettings`)

| Item | Result |
| --- | --- |
| Key | `HKCU\Control Panel\NotifyIconSettings` |
| Root values | `Version`, `MigrationStatus`, `UIOrderList` |
| `UIOrderList` | `REG_BINARY`, N × 8 bytes. Each entry is a little-endian `u64` equal to a subkey name. |
| Validation sample | 128 entries, 128 subkeys: all entries matched a subkey, all unique. Ordering matches array order 1:1. |
| Subkey values | `IconGuid`, `ExecutablePath`, `IconSnapshot`, and sometimes a 4th value; `IsPromoted` (DWORD) present on some subkeys. |
| Promoted count in sample | 0 |

**Implication:** reordering tray icons is a matter of rewriting the u64 array in `UIOrderList` (after backup + validation). Promotion semantics still need live verification in M2 (no promoted icons were observed in the initial sample).

### Transparency (`SetWindowCompositionAttribute`)

| Item | Result |
| --- | --- |
| Export | `user32!SetWindowCompositionAttribute` resolved via `GetProcAddress` |
| `--look` test | Applied acrylic: accent state `4` (`ACCENT_ENABLE_ACRYLICBLURBEHIND`), flags `0x20 | 0x40`, gradient `0xCC202020`; then restored state `0`. Taskbar appearance returned to normal. |

### Miscellaneous

| Item | Result |
| --- | --- |
| `TaskbarCreated` message | `0xC0C9` |
| `SHQueryUserNotificationState` | `5` (`QUNS_ACCEPTS_NOTIFICATIONS`, normal) at probe time |

## M1 implementation measurements

### Binary sizes (release profile, `opt-level="z"`, fat LTO, `codegen-units=1`, abort, strip)

| Artifact | Bytes |
| --- | --- |
| `taskbar-manager.exe` | 166,912 (~163 KB) |
| `probe.exe` | 145,408 |
| `tbm_style_dll.dll` (stub) | 9,216 |

### Smart daemon footprint (idle, release build, measured with PowerShell `Get-Process`)

| Metric | Value | Budget |
| --- | --- | --- |
| Working set | 744 KB | 2.5–4 MB idle (fail > 4 MB) — passes |
| Private bytes | 1,408 KB | 2.5–4 MB idle — passes |
| Threads | 4 | investigate; expected main + OS runtime threads |
| Handles | 136 | < 100 — **fails budget, open item** |

## M1 behaviour experiments

All experiments used the release build on the machine above; a temporary WinForms top-level window was used as the foreground application.

| Experiment | Observation |
| --- | --- |
| `autohide on` / `autohide off` | Immediate effect; `ABM_GETSTATE` read-back matched both times; `status` shows `autohide: on/off`. |
| `hide` / `show` | `ShowWindow(SW_HIDE)` on `Shell_TrayWnd` removes the taskbar; `hidden.flag` written; `show` restores and deletes marker; `status` shows `hidden_marker`. |
| Kill during hide (marker recovery) | With `hidden.flag` present, `smart on` printed `recovered: taskbar was hidden by a previous run; restored` and showed the taskbar. |
| Smart: overlapping window | A foreground window intersecting the resting taskbar rect caused auto-hide to turn on (`forced_autohide: yes`, `overlap: yes`); closing the window turned auto-hide off again. |
| Smart: maximized window | Maximized form → `maximized: yes`, auto-hide forced on; restore/unmaximize → off. |
| Smart: fullscreen window | Form covering its monitor (and `QUNS` fullscreen states) → `suppressed: yes`, auto-hide not forced. |
| Smart: Start / Task View hold | Foreground class `Windows.UI.Core.CoreWindow` / `MultitaskingViewFrame` → `hold: yes`; daemon leaves current state untouched. |
| Smart: external override | Turning auto-hide off via `autohide off` while `forced_autohide: yes` → next evaluation drops `forced` and sets the external guard; auto-hide is not re-forced until the trigger disappears (re-arms on next non-want). |
| Smart: user-enabled auto-hide | When auto-hide was already on before `smart on`, the daemon records `original auto-hide: on` and does not toggle it off on stop. |
| Smart: crash recovery | `Stop-Process -Force` on the daemon left `smart.flag` (`0`/`1`), leaving native auto-hide as-is; next `smart on` printed `recovered: restored auto-hide to off from a previous run`. |
| Smart: clean stop | `smart off` printed `smart auto-hide: stopped`; original auto-hide restored; `smart.flag` deleted. |
| Smart: single instance | Second `smart on` while running → `error: smart auto-hide is already running`. |
| Smart: status bits | `smart status` returned `enabled/forced_autohide/maximized/overlap/suppressed/hold` consistent with the foreground window after settle (one early read appeared stale due to querying before the test window actually closed/foreground changed). |
| Position: read | `position` printed `position: bottom (live: bottom)`; `status` shows `position: registry=bottom live=bottom`. |
| Position: set | Writing edge dword + broadcasting `WM_SETTINGCHANGE "ShellState"` (to `HWND_BROADCAST` and the primary tray window) did **not** move the taskbar. After 16 × 50 ms polls failed, the original bytes were restored, `WM_SETTINGCHANGE` re-broadcast, and the CLI returned `error: explorer did not move the taskbar live; registry restored to bottom`. `stuckrects3.bak` held the original blob and the live state remained bottom. |

## Conclusions

1. **Auto-hide** is reliable through `ABM_SETSTATE` + `ABM_GETSTATE` read-back; the registry auto-hide bit is stale and must not be read for state.
2. **Tray store** is a clean u64-ID order array + per-icon subkeys; writing while validating is feasible without `IconStreams`. Promotion behaviour is the remaining unknown.
3. **WCA acrylic** works out-of-process on this build and restores cleanly.
4. **XAML host** is present; the style DLL approach is viable but remains M5.
5. **Position live move** is not achievable on 26H2 through registry + `WM_SETTINGCHANGE`. The implementation is honest: it verifies and rolls back, never leaving registry and live state diverged.
6. **Event-driven smart auto-hide** meets latency needs with no idle timers; the main budget gap is the daemon handle count (136 vs < 100).

## Appendix: `windows` crate 0.58 API notes

Collected while building M0/M1 (useful for future contributors):

- `HWND.0` is `*mut c_void`; format with `hwnd.0 as isize`.
- Registry functions: `RegOpenKeyExW` returns `Result<HKEY>` and takes `uloptions: u32` (plain integer); `RegEnumKeyExW`, `RegEnumValueW`, `RegQueryValueExW`, `RegSetValueExW` return `WIN32_ERROR(pub u32)` where `.0 != 0` is an error.
- `RegEnumKeyExW` `lpclass` must be `PWSTR::null()`; `lpftLastWriteTime` may be `None`.
- `SHQueryUserNotificationState()` takes no arguments and returns `Result<QUERY_USER_NOTIFICATION_STATE>`; `.0` is `i32` with values 1..=7.
- `SHAppBarMessage(dwMessage: u32, pData: *mut APPBARDATA) -> usize`.
- `GetMessageW` returns `BOOL`; loop condition `r.0 > 0` (0 = WM_QUIT, -1 = error).
- `SetWinEventHook` returns `HWINEVENTHOOK` (raw pointer); check for null. `HMODULE::default()` maps to null; `WINEVENTPROC` is `Option<unsafe extern "system" fn(...)>`.
- `CreateWindowExW` returns `Result<HWND>`; use `HINSTANCE(hmod.0)`, `HWND::default()`, `HMENU::default()`, `PCWSTR::null()`.
- `FindWindowW(class, None)` returns `Result<HWND>`; use `.ok()` to test presence.
- `SendMessageTimeoutW(..., SMTO_ABORTIFHUNG, 500, Some(&mut res))` returns `LRESULT` (`.0 != 0` means success).
- `PostMessageW` returns `Result<()>`; `KillTimer`/`SetTimer` take plain `usize`/`u32` timer IDs.
- Handle wrapper types live in different modules: `HBRUSH` in `Graphics::Gdi`; `HICON`, `HCURSOR`, `HMENU` in `UI::WindowsAndMessaging`; `HINSTANCE`, `HMODULE` in `Foundation`; `HWINEVENTHOOK` in `UI::Accessibility`.
- `SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, ...)` with `PROCESS_POWER_THROTTLING_STATE { Version: 1, ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED, StateMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED }`; memory priority via `ProcessMemoryPriority` + `MEMORY_PRIORITY_INFORMATION { MemoryPriority: MEMORY_PRIORITY_LOW }`; `SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX)`.
- `AttachConsole(ATTACH_PARENT_PROCESS)` from `System::Console`.
