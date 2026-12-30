# Safety and Recovery

Taskbar Manager modifies shell state (auto-hide, hidden taskbar, tray registry, and in later milestones transparency and XAML styling). This document states the guarantees, how each failure is handled, and how to recover manually.

## 1. Invariants

These are non-negotiable and enforced by design and code review:

1. **No admin, `HKCU` only.** The tool never requests elevation. It only reads/writes its own keys and values under `HKCU` and files under `%APPDATA%\TaskbarManager`.
2. **Never touch Win10 `IconStreams`.** Tray work targets Windows 11 `HKCU\Control Panel\NotifyIconSettings` only.
3. **Backup before destructive write.** `StuckRects3\Settings` is written to `stuckrects3.bak` before modification; tray registry values (M2) are backed up before any write.
4. **Verify and roll back.** Every write that changes behaviour is verified (auto-hide read-back; live edge poll; tray read-back). On failure the original value is restored before returning an error.
5. **Ephemeral state is recoverable.** Anything that is memory-only in explorer (hidden taskbar, forced auto-hide, look styling) has a marker on disk and a restore path that requires no running process.
6. **No in-context injection from the core.** The core process never injects into or hooks inside explorer. Only the opt-in style DLL (M5) is loaded into explorer, and only while the user has enabled styling.
7. **Style DLL off by default** with kill switch, heartbeat, busy detection, build gate, and unload on disable (M5).
8. **No network, no telemetry.** The binary has no network code.
9. **Clean build, zero warnings**, with unit tests for parsing and decision logic.

## 2. What the tool changes

| Target | Change | Reversible by |
| --- | --- | --- |
| Native auto-hide (`ABM_SETSTATE`) | On/off | `autohide on/off`, Windows Settings, `smart off` restore |
| Taskbar visibility (`ShowWindow`) | Hidden via `hide` | `show`, `smart on` recovery, explorer restart |
| `StuckRects3\Settings` dword @12 | Edge (position attempt) | Automatic rollback; backup in `stuckrects3.bak` |
| `NotifyIconSettings` / `UIOrderList` *(M2)* | Tray mode/rules/order | Snapshots (30-deep ring) + backup; `tray reset` |
| Taskbar accent (`SetWindowCompositionAttribute`) *(M4)* | Style/tint/opacity | `look style normal`, restore on exit/crash recovery |
| Explorer XAML *(M5)* | Visual tree tweaks | `style off`, kill switch event, DLL restore on unload |

Not touched: `IconStreams`, other users' registry hives, system keys, services, scheduled tasks, drivers, network.

## 3. Failure model and recovery

### 3.1 Visibility (implemented, M1)

| Scenario | What happens | Recovery |
| --- | --- | --- |
| `smart` daemon killed/crashes while auto-hide was forced on | `smart.flag` still contains the pre-smart auto-hide state (`1`/`0`). Taskbar stays usable (native auto-hide). | Next `smart on` prints `recovered: restored auto-hide to <state> from a previous run` and restores it. User can also call `autohide on/off`. |
| Process killed after `hide` | `hidden.flag` remains; taskbar stays hidden. | `show`, or `smart on` (prints `recovered: taskbar was hidden by a previous run; restored`), or restart explorer. `status` shows `hidden_marker: yes`. |
| Clean stop (`smart off`, `WM_CLOSE`) | Daemon restores original auto-hide if it had forced it, deletes `smart.flag`. | — |
| Windows shutdown/logoff while forced | `WM_QUERYENDSESSION` allows shutdown; `WM_ENDSESSION` restores original auto-hide and deletes marker. | — |
| User disables auto-hide externally while daemon had forced it | `evaluate` detects `forced && !auto` → `forced = false`, `external_guard = true` (won't re-force until the next non-want evaluation). | Automatic; respects user intent. |
| Daemon enabled when user already had auto-hide on | `original_autohide = true`; daemon never sets `forced` while auto-hide stays on, and never disables the user's own auto-hide. | Automatic. |
| `ABM_SETSTATE` doesn't stick | `autohide::set` reads state back and returns `auto-hide change to <x> did not stick (reads <y>)`; `forced` is not set. | Exit 1 with error shown; nothing changed silently. |
| Foreground is Start, Task View, shell transition | `hold` rule returns early without changing state. | Automatic. |
| Fullscreen game/video/presentation | `QUNS_BUSY`, `QUNS_RUNNING_D3D_FULL_SCREEN`, `QUNS_PRESENTATION_MODE`, or foreground rect covering its monitor → `suppressed`. | Automatic. |
| Explorer restarts while daemon runs | `TaskbarCreated` broadcast refreshes resting rects and re-evaluates. Hidden taskbar state is lost with the old taskbar instance (marker stays until `show`/recovery). | Automatic for smart; `show` clears stale marker. |
| WinEvent hooks fail to install | Prints `warning: one or more WinEvent hooks failed to install; smart mode will be less responsive`. Message loop still handles `TaskbarCreated`, query, and stop. | Restart daemon; check event log/driver/AV interference. |
| `position <edge>` not picked up by explorer (26H2) | Original bytes restored, `WM_SETTINGCHANGE` re-broadcast, error `explorer did not move the taskbar live; registry restored to <previous>`, exit 1. | Automatic rollback; backup retained at `stuckrects3.bak`. |
| `StuckRects3\Settings` missing or wrong size | Error before any write (`is missing`, `unexpected size <n>`). | Nothing changed. |
| `%APPDATA%\TaskbarManager` cannot be created | Marker/backup writes fail; marker writes are best-effort, backup failure aborts the position write before registry change. | Position refuses to write without backup; fallback data dir `%TEMP%\TaskbarManager` when `APPDATA` unset. |
| Corrupt `smart.flag` | Any content other than `1` is treated as `0` (auto-hide off). | Manual `autohide on` if needed. |
| Stale `stuckrects3.bak` | Overwritten on next position attempt; not read automatically. | Reference copy for user. |

### 3.2 Tray guard (planned, M2)

| Scenario | Planned handling |
| --- | --- |
| External change to tray settings (user, shell update) | Guard thread re-applies desired state after 400 ms debounce; loop-safe (ignores own notifications; stops when state already matches). |
| Own write triggers registry notification | Suppressed by comparing desired vs actual state and a write-in-progress flag; no write storm. |
| Explorer restart | `TaskbarCreated`: re-resolve subkey IDs (they can change), re-apply rules/order; cooldown 30 s to prevent restart loops; notify user at most once per cooldown. |
| Bad/partial `UIOrderList` (unknown IDs, duplicates) | Validation rejects write; existing value left untouched; snapshot taken before any change. |
| Destructive/mistaken change | Restore from any of the last 30 snapshots or the pre-write backup; `tray reset` restores the initial snapshot. |

### 3.3 Look (planned, M4)

| Scenario | Planned handling |
| --- | --- |
| Process killed while styled | Marker records styling was applied; next start clears accent state (Normal) and removes marker; Windows default appearance restored. |
| Explorer restart | Re-apply style to new taskbar HWNDs on `TaskbarCreated`. |
| `SetWindowCompositionAttribute` missing/fails | Feature gate falls back to Normal style with a clear status message; no partial accents left (each apply is followed by read/verify or reset). |
| Clean exit | All taskbars set to accent state 0 (Normal) before exit. |

### 3.4 Style DLL (planned, M5)

| Scenario | Planned handling |
| --- | --- |
| Another XAML diagnostics consumer present | Busy status; styling stays disabled; no concurrent modification. |
| DLL crash or hang | Host heartbeat times out → host auto-disables, signals kill-switch event, unloads/requests restore; taskbar recovers by explorer restoring XAML defaults or user restarting explorer. |
| Disable styling | Kill-switch event set, DLL restores original visual tree values, host unloads DLL from explorer. |
| Windows build changes | Build ID recorded at enable; on mismatch styling auto-disables with a notice and is not re-applied. |
| Explorer restart loop | Re-apply with cooldown so repeated explorer crashes do not cause a reload storm. |

## 4. Privacy

- **No network access.** No sockets, no HTTP, no update check, no telemetry, no crash reporting upload.
- **Local files only** under `%APPDATA%\TaskbarManager`: markers, backup of the taskbar settings blob, snapshots, `config.toml`, logs (local only, size-capped, planned).
- **Registry scope**: only `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StuckRects3` (backed up), `HKCU\Control Panel\NotifyIconSettings` (M2, backed up), `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (M3 autostart, only when user enables it), and read-only theme/power queries.
- No personal data is collected or stored beyond what the OS already stores for taskbar/tray state.

## 5. User recovery checklist

If the taskbar disappears, won't auto-hide, or looks wrong:

1. **Taskbar hidden** — run `taskbar-manager show`, or
   `taskbar-manager smart on` then `smart off` (startup recovery restores hidden taskbar and any leftover forced auto-hide, then stops cleanly).
2. **Auto-hide stuck on/off** — `taskbar-manager autohide off` / `autohide on`, or Windows Settings → Personalization → Taskbar → Taskbar behaviors → Automatically hide the taskbar.
3. **Smart mode misbehaving** — `taskbar-manager smart off` (restores original auto-hide), `taskbar-manager status` to inspect bits.
4. **Stale state files** — stop smart mode, delete `%APPDATA%\TaskbarManager\hidden.flag` and `smart.flag`, run `show`.
5. **Taskbar stuck in a strange state** — restart explorer: Task Manager → Windows Explorer → Restart (or `taskkill /f /im explorer.exe` then launch `explorer.exe`). The registry edge is only ever left modified if explorer actually applied it; if in doubt, the original blob is in `%APPDATA%\TaskbarManager\stuckrects3.bak`.
6. **Tray icons wrong (M2+)** — `taskbar-manager tray reset` or restore a snapshot; backups of pre-write values are in `%APPDATA%\TaskbarManager\`.
7. **Taskbar look/style wrong (M4/M5)** — `taskbar-manager look style normal`, `taskbar-manager style off`, then restart explorer if needed.
8. **Last resort** — remove `%APPDATA%\TaskbarManager` and the autostart entry (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`); all shell state returns to Windows defaults (except autohide, which can be toggled in Settings).

## 6. Reporting a bug safely

Include: Windows build (`winver`), `taskbar-manager status` output, `probe.exe` output (contains no personal path data beyond the current registry values it prints — review before posting), and the sequence of commands before the issue. Never attach `%APPDATA%` snapshots without checking them for executable paths you don't want public.
