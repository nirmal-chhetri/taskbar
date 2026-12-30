# Taskbar Manager

A lightweight native Windows 11 taskbar manager written in Rust. Visibility control (auto-hide, smart auto-hide, hide/show), tray cleanup, taskbar transparency and optional XAML styling — with a single-digit-MB footprint, no admin rights, and a clean Adwaita-style interface.

> **Status:** early development.
> - **M0** — workspace scaffold + capability probe: done (`2a6dea3`)
> - **M1** — visibility engine + CLI: done (`b367501`)
> - **M2–M6** — tray engine, app shell, transparency, styling, hardening: planned — see [docs/roadmap.md](docs/roadmap.md)

## Why

Windows 11's built-in taskbar settings are all-or-nothing, and the free tools that fill the gaps each cover one slice: one hides the taskbar, another debloats the tray, another makes it transparent, another restyles it via XAML injection. Most carry tens of MB of runtime, background polling, or require running an installer as administrator.

Taskbar Manager is meant to be the one small native binary that does all of it, and stays out of the way when idle.

## Principles

- **Light** — single-digit MB total memory; measured M1 daemon: ~750 KB working set / ~1.4 MB private. No GUI framework, no runtime, no polling at idle.
- **Native** — pure Win32 via the `windows` crate and GDI. Drop egui/Slint/Electron-style stacks entirely.
- **Event-driven** — WinEvent hooks (`WINEVENT_OUTOFCONTEXT`) and one coalesced timer that only runs while events are streaming. 0% CPU at idle.
- **Safe and reversible** — `HKCU` only, never admin, never modifies protected shell state without a backup, every transient change has a crash marker and an automatic restore path.
- **Clean** — Adwaita/libadwaita boxed-list preferences UI, light and dark, monochrome symbolic icons, pill view switcher.
- **Fast** — cold start ≤ 150 ms target; panel open ≤ 10 ms warm; apply ≤ 3 ms.

## Features

| Area | Feature | Status |
| --- | --- | --- |
| Visibility | Native auto-hide on/off | Done (M1) |
| Visibility | Hide / show taskbar with crash-safe marker | Done (M1) |
| Visibility | Smart auto-hide daemon (maximized / overlap rules, fullscreen suppression) | Done (M1) |
| Visibility | Taskbar edge (left/top/right/bottom) | Partial (M1): read works; live move is not supported by 26H2 explorer via registry — see [docs/findings.md](docs/findings.md) |
| Tray | Show-all toggle, modes (Full / Custom / Compact), per-app rules, wildcard exclusions, drag reorder, 30-snapshot ring, change guard, explorer-restart handling | Planned (M2) |
| Look | 5 styles (Clear / Blur / Acrylic / Opaque / Normal), tint + opacity, 6 dynamic states | Planned (M4) |
| Style | Opt-in XAML restyling DLL with kill switch and auto-disable | Planned (M5) |
| App | Tray icon, Adwaita panel, hotkeys, `config.toml`, autostart, installer, ~30 locales | Planned (M3, M6) |

Full design details: [docs/architecture.md](docs/architecture.md) · [docs/roadmap.md](docs/roadmap.md).

## Quick start

Prerequisites: Rust stable (MSVC toolchain) and Visual Studio Build Tools with the Windows SDK. See [docs/development.md](docs/development.md).

```sh
cargo build --release
./target/release/taskbar-manager.exe status
```

The binary is a GUI-subsystem executable that doubles as its own CLI. When invoked with arguments it attaches to the parent console; when stdout is piped it prints normally.

```text
> taskbar-manager.exe status
taskbars: 1
  hwnd=0x101c8 class=Shell_TrayWnd visible=yes rect=(0, 816, 1536, 864)
autohide: off
position: registry=bottom live=bottom
hidden_marker: no
smart: off

> taskbar-manager.exe autohide on
autohide: on

> taskbar-manager.exe smart on
smart auto-hide: running (original auto-hide: off); run `smart off` to stop
```

Full command reference: [docs/cli.md](docs/cli.md).

## Repository layout

```text
.
├── Cargo.toml                  # workspace: crates/*, tools/probe
├── crates/
│   ├── common/                 # shared constants (paths, markers, limits)
│   ├── app/                    # taskbar-manager.exe
│   │   └── src/
│   │       ├── main.rs         # entry
│   │       ├── app.rs          # command dispatch
│   │       ├── cli.rs          # hand-rolled argument parser
│   │       ├── win/            # Win32 wrappers: hwnd, msg, reg, winevent, process
│   │       └── engine/
│   │           ├── state.rs    # %APPDATA% markers and backups
│   │           └── visibility/ # autohide, hide, smart, position
│   └── style-dll/              # opt-in XAML style DLL (cdylib, stub until M5)
├── tools/
│   └── probe/                  # M0 capability probe for the current Windows build
├── docs/                       # documentation (see below)
├── HANDOFF.md                  # working session handoff notes
└── CHANGELOG.md
```

Planned additions (M2–M6): `engine/tray_*`, `engine/look`, `engine/style_host`, `ui/`, `assets/`, `tools/bench/`. See [docs/architecture.md](docs/architecture.md).

## Documentation

| Document | What it covers |
| --- | --- |
| [docs/architecture.md](docs/architecture.md) | System design: components, process model, visibility engine, state files, low-footprint strategy, failure model |
| [docs/cli.md](docs/cli.md) | Command reference with outputs, exit codes and markers |
| [docs/ui-design.md](docs/ui-design.md) | Adwaita design system, panel views, components, GDI rendering plan |
| [docs/roadmap.md](docs/roadmap.md) | Milestones M0–M6, acceptance criteria, open items |
| [docs/decisions.md](docs/decisions.md) | Architecture decision records (ADRs) |
| [docs/safety.md](docs/safety.md) | Safety invariants, recovery guarantees, privacy |
| [docs/findings.md](docs/findings.md) | Probe results and empirical findings on Windows 11 26H2 |
| [docs/development.md](docs/development.md) | Toolchain, build, tests, conventions, measuring footprints |
| [CHANGELOG.md](CHANGELOG.md) | Version history |

## License

MIT — see [LICENSE](LICENSE).
