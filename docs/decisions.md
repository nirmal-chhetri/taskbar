# Architecture Decision Records

Each ADR records context, decision, and consequences. Status is Accepted unless noted.

---

## ADR-001: Pure Win32 + GDI for the UI (no GUI framework)

**Context.** The product requirement is an extremely light, fast, native Windows 11 taskbar manager with an Adwaita-style preferences panel. GUI stacks were evaluated from measured data:

| Stack | Reported footprint (Slint issue #3376 / typical reports) |
| --- | --- |
| winit software renderer | ~14.0 MB |
| Skia + D3D | ~17.5 MB |
| FemtoVG | ~51.1 MB |
| Skia + OpenGL | ~52.6 MB |
| egui typical | ~30–65 MB |

Reference native tools (TranslucentTB-style, WCA-based) run in a few MB, and the initial draft of this project (egui) implied a 10–15 MB+ floor before any feature work.

**Decision.** Build the panel with raw Win32 windows and GDI (double-buffered offscreen bitmap, custom-drawn widgets), using the `windows` crate only. No egui, Slint, tao, winit, or webview.

**Consequences.**
- Idle and panel footprint stays in the single-digit MB range (measured M1 daemon 744 KB WS).
- We own layout, paint, input, and focus logic (`ui/` modules); that is acceptable given a small fixed set of widgets.
- No built-in accessibility or DPI handling — must implement DPI scaling, keyboard navigation, and basic UIA/MSAA ourselves (planned M3).
- Faster cold start; no shader/texture initialization.

---

## ADR-002: Minimal dependency set

**Context.** Every dependency adds binary size, compile time, audit surface, and memory. The CLI is tiny; config is one TOML file; JSON only needed for locales/presets.

**Decision.** Dependencies limited to:
- `windows` 0.58 with per-crate feature lists (Win32 only);
- planned for M2/M3 config and locale work: `serde`, `toml`, `serde_json`.

Explicitly rejected: `clap` (hand-rolled parser in `cli.rs`), hotkey/tray crates (`RegisterHotKey`, `Shell_NotifyIcon` called via `windows`), any async runtime, logging crates (tiny ring-buffer logger planned), image/icon crates.

**Consequences.**
- M1 app has a single external dependency (`windows`); release exe 166,912 bytes.
- CLI parsing, error messages, and help text are owned code with unit tests.
- Adding a dependency requires justification in an ADR and feature-minimal configuration.

---

## ADR-003: Auto-hide via `ABM_SETSTATE`, verified by read-back

**Context.** Auto-hide can be toggled by writing `StuckRects3\Settings` byte 8 or by calling `SHAppBarMessage(ABM_SETSTATE)`. The probe showed the registry bit lags after `ABM_SETSTATE` and the registry blob is undocumented/version-specific.

**Decision.** Use `ABM_GETSTATE` to read and `ABM_SETSTATE` (`ABS_AUTOHIDE` / `ABS_ALWAYSONTOP`) to write; verify with a read-back and treat disagreement as an error. Read the registry blob only in the probe and for the taskbar edge (position), never for auto-hide state.

**Consequences.**
- Auto-hide changes take effect immediately and consistently.
- If a future Windows build changes `ABM_SETSTATE` semantics, `autohide::set` returns an explicit error instead of silently diverging.
- `StuckRects3` byte 8 is documented in [findings.md](findings.md) for reference only.

---

## ADR-004: Smart auto-hide toggles native auto-hide rather than hiding the taskbar

**Context.** "Auto-hide when a window is maximized or overlaps the taskbar" could be implemented by `ShowWindow(SW_HIDE)` on the taskbar, by moving the taskbar off-screen, or by toggling native auto-hide. Hiding/moving breaks edge-hover reveal, Start menu positioning, overflow flyouts, full-screen behaviour, and shell integration.

**Decision.** The daemon toggles Windows' own auto-hide (`ABM_SETSTATE`) based on the foreground window. It only ever turns auto-hide on/off; Windows handles reveal-on-hover, Start menu, and shell behaviour.

**Consequences.**
- Reveal-on-hover, Start, Task View, and fullscreen work natively.
- The daemon must carefully distinguish "auto-hide on because we forced it" from "user enabled auto-hide" (`forced`, `original_autohide`, `external_guard`) and restore the original state on stop/crash.
- Polling the shell is unnecessary: foreground and foreground-rect changes come from WinEvent hooks.
- Interacting with the taskbar itself (clicking tray, hovering for reveal) briefly makes the taskbar foreground or shows shell UI — handled by the ignored-class list and `hold` rule.

---

## ADR-005: Crash safety through file-based markers

**Context.** Transient changes (hidden taskbar, forced auto-hide, applied look) must be undone even if the process crashes, is killed, or the machine powers off. Keeping restoration logic inside the process is not enough.

**Decision.** Before or with every transient change, write a small marker file in `%APPDATA%\TaskbarManager`:
- `hidden.flag` — taskbar hidden by this tool;
- `smart.flag` — pre-smart auto-hide state (`1` = auto-hide was on, `0` = off).

On next `smart on` (and on the daemon's startup), pending markers are applied in reverse: taskbar shown, auto-hide restored, markers deleted. Clean shutdown also restores and deletes.

**Consequences.**
- No background process is needed to recover; the user can always run `show` or `smart on`.
- Recovery is idempotent; `status` exposes marker state (`hidden_marker: yes`).
- Marker writes ignore I/O errors (worst case equivalent to never having written; native Windows state remains usable).
- Limitation: markers are only consumed by this tool's next start; a user who never runs it again after `hide` can restore with `show` or Windows Settings. Documented in [safety.md](safety.md).

---

## ADR-006: Tray state lives in `NotifyIconSettings` / `UIOrderList` (planned M2)

**Context.** Windows 11 (22H2+) stores tray icon settings in `HKCU\Control Panel\NotifyIconSettings`, unlike Windows 10's `IconStreams` binary blob. The M0 probe validated the structure: root values `Version`, `MigrationStatus`, `UIOrderList` (`REG_BINARY`, N × little-endian u64, each equal to a subkey name, 128/128 matched and unique); subkeys with `IconGuid`, `ExecutablePath`, `IconSnapshot`, sometimes `IsPromoted`.

**Decision.** The tray engine (M2) reads and writes `NotifyIconSettings` and `UIOrderList` directly. It never touches `IconStreams`. Every destructive write is preceded by a backup under `%APPDATA%\TaskbarManager\` and followed by read-back verification.

**Consequences.**
- Works with the actual Windows 11 format without injecting into explorer.
- Format is undocumented; presence and parse validation are feature-gated (probe counts mismatches).
- External changes by the shell or user must be anticipated → guard thread + snapshots (ADR not needed separately; see roadmap M2).

---

## ADR-007: Transparency through `SetWindowCompositionAttribute` out-of-process

**Context.** Taskbar transparency can be done by injecting into explorer or by calling the (undocumented but stable) `user32!SetWindowCompositionAttribute` on the taskbar window handle from our own process. The probe confirmed the export exists and `--look` applied and restored acrylic (state 4, flags `0x20|0x40`) cleanly on this build.

**Decision.** Implement the Look feature with `SetWindowCompositionAttribute` + `ACCENT_POLICY` from the core process on taskbar HWNDs, resolved via `GetProcAddress` at runtime, feature-gated with a fallback to "Normal" if the export is missing or fails.

**Consequences.**
- No injection for transparency; crash of our process leaves only the accent state to be cleared (marker + restore on next start).
- The API is undocumented and may change across builds; probe verifies each build; fallback keeps the app functional.
- Dynamic states require re-applying the accent when state/style changes, driven by the existing WinEvent pipeline; explorer restart requires re-apply on `TaskbarCreated`.

---

## ADR-008: Opt-in isolated XAML style DLL

**Context.** Restyling taskbar XAML requires code inside explorer (XAML diagnostics API). In-process injection into explorer is risky (crashes/freezes take down the shell: black taskbar, lost tray). Users may run other XAML modifiers (e.g. Windhawk mods).

**Decision.** Ship XAML styling as a separate DLL (`tbm_style_dll`), injected into explorer only while the user has explicitly enabled styling. All safety controls are mandatory: off by default, single diagnostics consumer (Busy if another holds it), kill-switch event, host heartbeat with auto-disable, auto-disable on Windows build change, unload on disable, re-apply after explorer restart, cooldown to avoid loops.

**Consequences.**
- Core process and binary contain no injection code; the DLL is a separate ≤ 300 KB artifact that most users never load.
- Failures in the DLL are contained and recovered by disabling styling (explorer restart as last resort).
- The feature is inherently build-fragile; the build gate and opt-in are the mitigation.

---

## ADR-009: Probe undocumented behavior and feature-gate it with a fallback

**Context.** Several mechanisms (StuckRects3 layout, WCA, NotifyIconSettings, XAML diagnostics) are undocumented and can change between Windows builds. The position experiment showed a real limit: on 26H2, writing the edge and broadcasting `WM_SETTINGCHANGE "ShellState"` does not move the taskbar live.

**Decision.** Anything undocumented is (a) verified at runtime or build time by the probe, (b) wrapped in a feature gate with a working fallback path, (c) never leaves the system in a modified state when it fails. Position writes are backed up and rolled back immediately on verification failure.

**Consequences.**
- The position command is honest and safe but currently non-functional for live moves on 26H2 — kept as a gated fallback rather than removed, to revisit when a mechanism is known.
- Each new Windows build starts with `probe run` to re-verify assumptions (findings are recorded in [findings.md](findings.md)).

---

## ADR-010: Event-driven, zero polling, coalesced timer

**Context.** CPU budget is 0% idle and < 5 wakeups/min; polling the foreground window or taskbar rects every 100 ms would blow both.

**Decision.** All reactions are event-driven:
- `SetWinEventHook(EVENT_SYSTEM_FOREGROUND | EVENT_OBJECT_LOCATIONCHANGE, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS)`;
- location-change events filtered to the foreground window's root before posting;
- events coalesce through a single `PostMessage(TBM_MSG_ARM)` → one `SetTimer(120 ms)` → evaluate → `KillTimer`;
- registry changes (M2 guard) use `RegNotifyChangeKeyValue`;
- timers are created only when work is pending and destroyed after.

**Consequences.**
- No wakeups when nothing changes; CPU 0% at idle.
- Worst-case reaction latency is debounce (120 ms) + evaluation (a few ms) + shell apply; verified in M1 tests to complete within ~300 ms.
- Event filtering must stay conservative (e.g. location-change only for foreground root) to avoid wakeups from unrelated window animations.

---

## ADR-011: Size-optimized release profile

**Context.** Binary size budget: exe ≤ 1.6 MB, fail > 2 MB; style DLL ≤ 300 KB.

**Decision.** Workspace release profile: `opt-level = "z"`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = true`. Avoid generic-heavy code and string formatting in hot paths; use `&'static str` for messages.

**Consequences.**
- M1 exe is 166,912 bytes (~163 KB) with the full visibility engine and CLI.
- Abort-on-panic means no unwinding; all cleanup paths rely on explicit code and markers (consistent with ADR-005).

---

## ADR-012: One GUI-subsystem executable; hidden daemon window for IPC

**Context.** The tool needs a CLI, a daemon, and (later) a tray icon/panel. Shipping two executables duplicates code and size. Not attaching a console keeps double-click launch clean.

**Decision.** Build one exe with `#![windows_subsystem = "windows"]`. When invoked with arguments, call `AttachConsole(ATTACH_PARENT_PROCESS)` and behave as a CLI; piped output works regardless. The daemon owns a hidden top-level window of class `TbmDaemonWnd` (`WS_POPUP | WS_EX_TOOLWINDOW`) that receives `TaskbarCreated`, custom control messages (`TBM_MSG_ARM`, `TBM_MSG_QUERY`), and `WM_CLOSE`; the CLI discovers it with `FindWindowW` and communicates with `PostMessageW`/`SendMessageTimeoutW(500 ms, SMTO_ABORTIFHUNG)`. Single instance is enforced by the window's existence.

**Consequences.**
- No second binary, no named pipe setup; IPC is cheap and cannot hang the CLI (timeout).
- `WM_CLOSE` is the stop signal; `stop()` polls for window destruction up to 2 s.
- Future panel/tray icon live in the same process and window hierarchy (M3).

---

## ADR-013: Safety invariants as non-negotiable constraints

**Context.** A taskbar manager modifies shell state; a bug can leave a user without a taskbar or break tray icons. Trust is the main product risk.

**Decision.** The following invariants are enforced in code review and architecture, not configurable:
1. Never touch Win10 `IconStreams`; never require admin; `HKCU` and `%APPDATA%` only.
2. Backup before any destructive registry write; verify after; roll back on failure.
3. Ephemeral state is memory-only + crash marker, always recoverable.
4. Core never injects or hooks in-context; only the opt-in style DLL touches explorer.
5. Style DLL off by default; kill switch, heartbeat, busy detection, build gate, unload on disable.
6. No network access, no telemetry.
7. Clean build, zero warnings; unit tests for parsing and decision logic.

**Consequences.** Detailed failure/recovery guarantees in [safety.md](safety.md). Features that cannot meet these invariants are not shipped (e.g. position write rolls back rather than leaving the registry diverged from the live taskbar).
