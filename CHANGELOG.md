# Changelog

All notable changes to this project are documented in this file.
Format based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning follows [SemVer](https://semver.org/).

## [Unreleased]

### Added
- Full documentation set in `docs/` (architecture, CLI reference, UI design, roadmap, ADRs, safety, findings, development guide).
- LICENSE (MIT) and CHANGELOG.
- Unit tests for CLI parsing, window/taskbar geometry, and smart auto-hide decision logic.

## [0.1.0] — M0/M1

### Added — M0 (`2a6dea3`)
- Cargo workspace: `crates/common`, `crates/app`, `crates/style-dll`, `tools/probe`.
- Size-optimized release profile (`opt-level="z"`, fat LTO, single codegen unit, abort, strip).
- Capability probe (`tools/probe`): Windows build info, taskbar windows/rects/monitors, `StuckRects3` blob, `ABM_GETSTATE`/`ABM_GETTASKBARPOS`, `NotifyIconSettings` + `UIOrderList` validation, `SetWindowCompositionAttribute` availability (with optional `--look` test), XAML host detection, user notification state, `TaskbarCreated` message, process memory.

### Added — M1 (`b367501`)
- `win/` wrappers: taskbar window enumeration, registry RAII key, window messages, WinEvent hooks, process power throttling / memory priority / working-set trim.
- Visibility engine:
  - `autohide` — read/set native auto-hide via `ABM_GETSTATE` / `ABM_SETSTATE` with read-back verification.
  - `hide` — hide/show all taskbar windows with `hidden.flag` crash marker.
  - `smart` — event-driven smart auto-hide daemon: WinEvent hooks, 120 ms coalesced timer, maximized and overlap rules against cached resting taskbar rects, fullscreen suppression, Start/Task View hold, external override guard, `smart.flag` crash recovery, `TaskbarCreated` handling, single-instance hidden daemon window.
  - `position` — read edge from `StuckRects3` and live via `ABM_GETTASKBARPOS`; set with backup, notify, live verification and automatic rollback on failure.
- CLI: `status`, `hide`, `show`, `autohide [on|off]`, `smart [on|off|status]`, `position [edge]`, `help`.
