# Roadmap

Milestones with scope, deliverables, and acceptance criteria. Status is per commit on `main`.

| Milestone | Title | Status | Commit |
| --- | --- | --- | --- |
| M0 | Toolchain, workspace scaffold, capability probe | Done | `2a6dea3` |
| M1 | Visibility engine + CLI | Done | `b367501` |
| M2 | Tray engine | Planned | — |
| M3 | App shell: tray icon, Adwaita panel, config, IPC, installer | Planned | — |
| M4 | Look: taskbar transparency and dynamic states | Planned | — |
| M5 | Style: opt-in XAML restyling DLL | Planned | — |
| M6 | Hardening, benchmarking, localization, release | Planned | — |

---

## M0 — Foundation (done, `2a6dea3`)

Scope delivered:

- Rust workspace with `crates/common`, `crates/app`, `crates/style-dll`, `tools/probe`; `windows` 0.58 with minimal feature set; size-optimized release profile.
- Capability probe validating every OS assumption on the live build: taskbar windows/monitors/DPI, `StuckRects3` layout, `ABM_GETSTATE`/`ABM_GETTASKBARPOS`, `NotifyIconSettings` + `UIOrderList` (128/128 u64 entries matched subkeys), `SetWindowCompositionAttribute` export + `--look` acrylic test, XAML host child window, `SHQueryUserNotificationState`, `TaskbarCreated`, process memory.
- Findings recorded in [findings.md](findings.md).

Acceptance: probe builds and runs clean on Windows 11 26H2 build 26300.10251; all assumptions above confirmed or flagged.

---

## M1 — Visibility engine + CLI (done, `b367501`)

Scope delivered:

- `win/` layer (hwnd, msg, reg, winevent, process) with RAII registry and hook wrappers.
- `autohide` — `ABM_GETSTATE`/`ABM_SETSTATE` with read-back verification.
- `hide` — hide/show all taskbars with `hidden.flag` marker and startup recovery.
- `smart` — event-driven smart auto-hide daemon:
  - hidden `TbmDaemonWnd` window, `TBM_MSG_ARM`/`TBM_MSG_QUERY`, `TaskbarCreated` handling;
  - `EVENT_SYSTEM_FOREGROUND` + foreground-filtered `EVENT_OBJECT_LOCATIONCHANGE` out-of-context hooks;
  - 120 ms coalesced timer (armed only by events, killed after evaluation);
  - rules: maximized / overlap vs resting rects; hold for Start/Task View/shell transitions; fullscreen suppression (QUNS 2/3/4 or geometry covering monitor); ignored desktop/taskbar classes;
  - external override guard; never disables user-enabled auto-hide; restores original state on clean stop;
  - `smart.flag` crash marker with restore on next start; `WM_QUERYENDSESSION`/`WM_ENDSESSION` handling;
  - EcoQoS throttling, low memory priority, working set trim.
- `position` — read (registry + live) and safe set with backup, notify, live verification, rollback.
- CLI: `status`, `hide`, `show`, `autohide [on|off]`, `smart [on|off|status]`, `position [edge]`, `help`; exit codes 0/1/2.
- Unit tests: CLI parsing (6), geometry + `Eval::want` (3) — 9 passing.

Measured: release exe 166,912 bytes, build 0 warnings; daemon 744 KB WS / 1,408 KB private / 4 threads / 136 handles.

Acceptance: all commands verified live on this machine (autohide round-trip, hide/show incl. crash recovery, smart scenarios overlap/maximized/fullscreen/hold/external-override/kill-recovery/clean-stop, position read + safe rollback); `cargo test` green; committed and pushed.

Carry-over items:

- [ ] Daemon handles 136 vs < 100 budget (profile and reduce; M6).
- [ ] Position live-apply mechanism unsupported on 26H2 (open research item; M4+).
- [ ] Re-cache resting taskbar rects on display configuration change (currently only on `TaskbarCreated`).

---

## M2 — Tray engine (planned)

Goal: control which tray icons appear in the taskbar tray, their order, and protect those settings against external changes.

### Deliverables

- `engine/tray_store.rs`
  - Read `HKCU\Control Panel\NotifyIconSettings`: root values (`Version`, `MigrationStatus`, `UIOrderList`), subkeys (u64 string names) with `IconGuid`, `ExecutablePath`, `IconSnapshot`, `IsPromoted`.
  - Parse and write `UIOrderList` as N × little-endian u64 array; every entry must match a subkey name; validate uniqueness before any write.
  - Never touch Win10 `IconStreams`.
  - Write path: backup existing values to `%APPDATA%\TaskbarManager\` before write, write, read back and verify, rollback on mismatch.
- Modes: **Full**, **Custom**, **Compact**.
- Per-app rules: promote/hide keyed by executable path and `IconGuid`; wildcard exclusions (`*`, `?`) matched case-insensitively against executable name/path.
- Reorder: compute desired `UIOrderList`, write with verification.
- `engine/tray_snapshots.rs`: ring buffer of up to `MAX_SNAPSHOTS` (30) snapshots under `%APPDATA%\TaskbarManager\snapshots\`; create/restore/list/prune.
- `engine/tray_guard.rs`: watcher thread using `RegNotifyChangeKeyValue` (no polling), 400 ms debounce; re-applies desired state on external change; loop-safe (ignores notifications caused by its own write / stops re-applying if state already matches); clean shutdown.
- Explorer restart handling: `TaskbarCreated` → re-resolve tray subkeys (IDs change on restart), re-apply, cooldown 30 s so repeated restarts don't loop, notify the user at most once per cooldown window.
- CLI subcommands under `tray`: `status`, `show-all on|off`, `mode full|custom|compact`, `promote <exe>`, `hide <exe>`, `exclude <pattern>`, `order`, `snapshot [list|create|restore <id>]`, `reset`.
- Unit tests: `UIOrderList` encode/decode/validate, wildcard matching, rule evaluation, snapshot ring rotation, guard debounce/loop-safety decision function.

### Acceptance criteria

- On this machine: changing mode/promotion via CLI reflects in tray after explorer picks up the change; reorder persists across explorer restart; `tray_store` round-trip leaves `NotifyIconSettings` byte-identical when no-op.
- Guard re-applies a simulated external change within ~1 s (400 ms debounce + write) without looping (no write storm: ≤ 1 write per external change).
- Explorer restart: state re-applied once, no more than one notification, cooldown respected.
- 30-snapshot ring: rotating past 30 prunes oldest; restore works after a destructive change; backup file present before every write.
- `cargo test` green; release build 0 warnings; daemon idle memory remains within budget.

### Risks / open questions

- Whether `IsPromoted`/mode semantics behave identically for all icon types (UWP vs Win32) — verify with real apps; probe counted 0 promoted in the initial sample.
- Windows may rewrite `UIOrderList` on icon changes; guard must distinguish legitimate shell updates from drift. Fallback: reapply only on boot/explorer restart/manual action if guard proves noisy.

---

## M3 — App shell (planned)

Goal: a persistent tray icon + the Adwaita panel UI in the same process as the daemon, plus configuration and installation.

### Deliverables

- Tray icon (`Shell_NotifyIconW`) with context menu; left click toggles panel; tooltip with state.
- GDI panel implementing [ui-design.md](ui-design.md): Visibility view (all M1 features), Tray view (M2 features), Style view shells for M4/M5; light + dark; per-monitor DPI; keyboard navigation; UIA/MSAA basics.
- `config.rs`: `%APPDATA%\TaskbarManager\config.toml` (serde + toml), schema-versioned, atomic write (temp + rename), defaults on missing/invalid with warning.
- `ipc.rs`: single-instance handshake; second launch sends `open`/command to running instance via hidden window message; CLI commands operate through IPC when daemon running.
- Autostart: `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` entry managed from panel; no scheduled task, no service.
- Hotkeys (`RegisterHotKey`): toggle panel, toggle hide, toggle smart.
- `i18n.rs` + JSON locale files (English first); strings extracted from all UI and CLI output.
- Installer: per-user installer script (no admin), Start Menu shortcut, uninstall that removes autostart entry and restores any forced state.
- `win/dpi.rs`, `win/timer.rs`, `win/hotkey.rs`.

### Acceptance criteria

- Panel opens ≤ 10 ms warm / ≤ 25 ms cold; closes releasing back buffer; idle private WS within 2.5–4 MB budget with panel closed (panel open peak ≤ 10 MB).
- Every panel control maps 1:1 to a CLI command/engine call and reflects live state (`smart` bits, tray state).
- Light/dark parity with the v4 mockup; keyboard-only operation of all controls; DPI 100%/125%/150% layouts correct.
- Config round-trip, invalid config falls back safely; autostart on/off leaves no residue; single-instance holds under rapid double-launch.
- Release exe remains ≤ 1.6 MB; < 40 GDI objects while panel open.

---

## M4 — Look: transparency and dynamic states (planned)

Goal: style the taskbar background out-of-process without injection.

### Deliverables

- `engine/look.rs` using `SetWindowCompositionAttribute` + `ACCENT_POLICY` on all taskbar window handles (resolved dynamically from `user32`; feature-gated with graceful fallback if missing).
- Five styles: **Clear** (blur/transparent), **Blur**, **Acrylic** (probe-verified state 4), **Opaque**, **Normal** (Windows default; removes accent).
- Tint color + opacity applied to gradient color; validated ranges.
- Six dynamic states driven by the event pipeline (foreground, location change, Start/Search/Task View class detection, battery saver via `GetSystemPowerStatus`, fullscreen suppression reuse): maximized, Start, Search, Task View, battery saver, fullscreen.
- Persistence in `config.toml`; ephemeral styling reverted on clean exit and on crash recovery (marker records that styling was applied; startup/next run clears accent state 0 and deletes marker).
- Re-apply on explorer restart (`TaskbarCreated`) and on taskbar HWND change.
- CLI `look` subcommands: `style <clear|blur|acrylic|opaque|normal>`, `tint <hex>`, `opacity <0-100>`, `status`.
- Panel Style → Look group wired.

### Acceptance criteria

- All five styles apply and restore cleanly on this machine; no visual artifact for taskbar flyouts, Start, or overflow.
- Explorer restart while styled: reapplied without user action; killed process: next start clears styling, Windows default restored.
- Dynamic state switches observed to change style within 2 evaluations (≤ ~300 ms) with no timer running at idle.
- Idle footprint unchanged within budget; no handles leaked per apply cycle (loop 1000 applies).

---

## M5 — Style: opt-in XAML restyling DLL (planned)

Goal: optional visual restyling of taskbar XAML (Windhawk Taskbar Styler approach) behind strict safety controls.

### Deliverables

- `tbm_style_dll.dll`: XAML diagnostics client; find target taskbar XAML root; apply preset visual-tree modifications; restore original values on unload; no network, no file writes.
- `engine/style_host.rs`: enable/disable only while user opted in; inject DLL into explorer only when enabled; unload on disable.
- Safety controls (all required):
  - Off by default; never enabled implicitly.
  - Single XAML diagnostics consumer: if another injector holds the diagnostics session, report Busy and stay disabled (no fight).
  - Named kill-switch event checked on a short timer inside the DLL; host sets event on disable/crash/exit.
  - Heartbeat: DLL signals liveness; host auto-disables after missed heartbeats.
  - Auto-disable on Windows build change (record build at enable; mismatch → disabled + notice).
  - Re-apply after explorer restart (cooldown to avoid loops).
  - Ignore list / explicit confirmation dialog on first enable with plain-language warning.
- Presets (e.g. compact, rounded, custom colors) stored in the DLL or config; validated before apply.
- CLI `style on|off|status|preset <name>`.

### Acceptance criteria

- With styling off: DLL is never loaded into explorer (verify no module listed).
- Enable → preset visible; disable → taskbar returns to stock appearance; kill switch and host crash both result in unload or restore.
- Second injector present → clear Busy status, no crash, no XAML corruption.
- Build mismatch → auto-disabled with message.
- DLL ≤ 300 KB; explorer stability verified over a stress cycle (apply/restore × 50, explorer restart × 5).

---

## M6 — Hardening, benchmarking, localization, release (planned)

### Deliverables

- `tools/bench`: measures private WS, handle/GDI counts, wakeups per minute, cold start, panel open/apply latency; CI budget gates at the fail thresholds (idle WS > 4 MB, panel peak > 12 MB, exe > 2 MB, ≥ 5 wakeups/min, ≥ 100 handles, ≥ 40 GDI).
- Fix open items: daemon handle count (136 → < 100), thread count audit, display-change rect cache refresh, position live-apply research outcome.
- 72 h soak test (idle + event storm + explorer restarts) with leak checks.
- VM matrix: clean Windows 11 installs across supported builds/editions; probe re-run to confirm feature gates.
- Localization to ~30 locales with layout checks (pseudo-localization test).
- User documentation final pass (README, in-app help), release packaging (portable zip + per-user installer), version tagging.

### Acceptance criteria

- All budgets pass in CI and on reference hardware; soak shows no handle/GDI/memory growth.
- Feature gates verified on at least two Windows builds; unsupported features degrade with a clear message (position example).
- Installer/uninstaller clean on a fresh user profile; all locales load without fallback strings; docs match shipped behavior.

---

## Cross-milestone open items

| Item | Status | Notes |
| --- | --- | --- |
| Taskbar position live move | Open | Registry + `WM_SETTINGCHANGE` ignored by 26H2 explorer; M1 safely rolls back. Needs research (shell automation / undocumented interface) or stay read-only with UI messaging. |
| Handle count 136 (> 100 budget) | Open | Profile daemon handles; expected cause: WinEvent hook state / per-thread objects. M6. |
| Daemon threads = 4 | Open | Audit after M2 adds the guard thread. |
| `IsPromoted` write semantics | Open | Verify in M2 on real tray icons. |
| Style DLL compatibility across builds | Known risk | Mitigated by build gate + opt-in; revisit presets per build if XAML tree changes. |
| Docs screenshots | Open | Capture from the M3 panel once built. |
