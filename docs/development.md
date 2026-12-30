# Development Guide

How to build, test, run, and measure Taskbar Manager.

## 1. Prerequisites

- Windows 11 (validated on 26H2, build 26300.10251).
- Rust stable with the MSVC toolchain (`stable-x86_64-pc-windows-msvc`). Tested with rustc/cargo 1.101.0.
- Visual Studio Build Tools with MSVC 14.51 and Windows SDK 10.0.26100.0 (linker + Windows import libs).
- Git for Windows (Git Bash works; all commands below assume bash).

In Git Bash, cargo is not on PATH by default in a fresh shell:

```sh
export PATH="$USERPROFILE/.cargo/bin:$PATH"
```

## 2. Build and test

```sh
export PATH="$USERPROFILE/.cargo/bin:$PATH"
cargo build --release          # workspace release build; target/release/taskbar-manager.exe
cargo test                     # unit tests (9 at M1)
cargo build --release --bin probe
```

Current build facts: release build ~25 s cold, 0 warnings. Do not commit code that builds with warnings.

### Running the CLI

The exe is GUI-subsystem. In an interactive console it calls `AttachConsole(ATTACH_PARENT_PROCESS)`; when output is piped (reliable in Git Bash / Windows Terminal), it prints normally:

```sh
./target/release/taskbar-manager.exe status | cat
./target/release/taskbar-manager.exe autohide on
./target/release/taskbar-manager.exe smart on      # blocks as daemon; run in its own terminal or background
./target/release/taskbar-manager.exe smart off
```

### Running the probe

```sh
./target/release/probe.exe          # read-only inspection
./target/release/probe.exe --look   # briefly applies acrylic to the taskbar, then restores
```

Re-run the probe on any new Windows build and update [findings.md](findings.md).

## 3. Measuring footprint

PowerShell snippet (works from any shell):

```powershell
Get-Process taskbar-manager -ErrorAction SilentlyContinue | ForEach-Object {
  'pid=' + $_.Id +
  ' ws_kb=' + [int]($_.WorkingSet64 / 1KB) +
  ' private_kb=' + [int]($_.PrivateMemorySize64 / 1KB) +
  ' threads=' + $_.Threads.Count +
  ' handles=' + $_.HandleCount
}
```

Latest M1 daemon reading: `ws_kb=744 private_kb=1408 threads=4 handles=136`.

More detail for handles/proving leaks (optional):

```powershell
$p = Get-Process taskbar-manager
$p.Threads | ForEach-Object { 'tid=' + $_.Id + ' state=' + $_.ThreadState + ' wait=' + $_.WaitReason }
```

Binary sizes:

```sh
ls -l target/release/taskbar-manager.exe target/release/probe.exe target/release/tbm_style_dll.dll
```

Current: `taskbar-manager.exe` 166,912 bytes, `probe.exe` 145,408 bytes, `tbm_style_dll.dll` 9,216 bytes.

## 4. Code conventions

- Edition 2021, workspace resolver 2; crate deps via `workspace = true`.
- Release profile is defined once in the root `Cargo.toml` (`opt-level="z"`, fat LTO, 1 CGU, abort, strip). Do not override per crate.
- `windows` crate features are added minimally to the crate that needs them (workspace-level `windows` features array). Avoid enabling broad feature sets.
- No comments unless the *why* is non-obvious (hidden constraint, workaround, subtle invariant). Doc comments only where they carry real information.
- User-facing strings: plain, sentence case, no implementation jargon; errors start lowercase after `error: ` in output. Keep strings `&'static str` where possible (size).
- Errors are `Result<T, String>` in engine code; CLI maps `Err` to `error: <msg>` and exit code 1.
- `unsafe` stays inside `win/` wrappers or small documented blocks in engine modules; RAII wrappers (`reg::Key`, `winevent::Hook`) for anything that must be released.
- Layout constants live in `crates/common` or the relevant module; no magic numbers spread across files (e.g. `EDGE_OFFSET = 12`, `DEBOUNCE_MS = 120`).
- New state that must be undone on exit needs a marker in `%APPDATA%\TaskbarManager` + recovery path; see [safety.md](safety.md).
- Never touch Win10 `IconStreams`; `HKCU` only; back up before destructive registry writes.

### Adding dependencies

Only `windows`, `serde`, `toml`, `serde_json` are planned. Any other dependency needs an ADR in [decisions.md](decisions.md) and must be justified against binary size and memory budgets.

## 5. Windows crate 0.58 pitfalls

Collected while building M0/M1; full list in [findings.md](findings.md#appendix-windows-crate-058-api-notes). The most common:

- `HWND.0` is `*mut c_void` → cast `as isize` for hex/ints.
- Registry query/enum/set functions return `WIN32_ERROR(u32)` (`.0 != 0` is error); `RegOpenKeyExW` returns `Result` and takes `uloptions: u32`.
- `SHQueryUserNotificationState()` takes no args → `Result<QUERY_USER_NOTIFICATION_STATE>`, `.0` is i32.
- `GetMessageW` loop must check `r.0 > 0` (0 = quit, -1 = error).
- `SetWinEventHook` returns a raw `HWINEVENTHOOK`; check null; pass `HMODULE::default()` for the module.
- `CreateWindowExW` returns `Result<HWND>`; `FindWindowW` returns `Result<HWND>` (`.ok()`).
- Handle types come from different modules (`HBRUSH` from Gdi, `HICON`/`HCURSOR`/`HMENU` from WindowsAndMessaging, `HINSTANCE`/`HMODULE` from Foundation).

## 6. Testing

- Unit tests live in `#[cfg(test)] mod tests` next to the code:
  - `cli.rs`: parsing of every command/variant, invalid arguments, help.
  - `smart.rs`: geometry helpers (`touching_edges_do_not_overlap`, `covers_requires_full_screen`) and `Eval::want` logic.
- Pure functions should be tested; live shell behaviour is verified manually on this machine (see "Live verification" below) until automated integration tests/bench exist (M6 `tools/bench`).
- Live verification recipes used in M1:
  - autohide: `autohide on`, `autohide`, `autohide off`, `status`.
  - hide/show: `hide`, `status` (`hidden_marker: yes`), `show`, `status`.
  - smart: generate a foreground test window (e.g. a small PowerShell WinForms form: normal/overlapping, maximized, fullscreen, or just the Start menu), then `smart status` and watch `forced_autohide`/`maximized`/`overlap`/`suppressed`/`hold`. Kill the process (`Stop-Process -Force`) to test `smart.flag` recovery; `smart off` for clean stop.
  - position: `position` (read); `position left` should fail with rollback on 26H2 and leave `position` at `bottom`; check `stuckrects3.bak` exists.
- After tests, leave the system in a clean state: `smart off`, `autohide off` (unless the user wants it on), `show`, and delete stale markers.

## 7. Git workflow

- Branch `main`; remote `origin` = `https://github.com/nirmal-chhetri/taskbar.git`. No `gh` CLI on the dev machine; credential manager handles auth.
- **Confirm with the user before any `git push`.** Push authorization is per request, not standing.
- Never force-push, never skip hooks, never rewrite history.
- Never commit or modify other agents'/sessions' in-progress files. Stage specific files only (`git add <paths>`), never `git add -A`; `outputs/`, `work/`, `target/` are scratch and must stay out of commits.
- Commit message style: short imperative summary with a conventional-style prefix, e.g.:
  - `chore: scaffold workspace and add M0 capability probe`
  - `feat(m1): visibility engine and CLI`
  - `docs: add architecture, CLI, UI, roadmap and safety documentation`
- Before committing: `cargo build --release` and `cargo test` must both pass with zero warnings; review `git status` and `git diff --staged` to ensure only intended files are included.

## 8. Repository navigation

| Where | What |
| --- | --- |
| `crates/common/src/lib.rs` | App identity and shared constants (`CONFIG_DIR`, `SNAPSHOT_DIR`, `MAX_SNAPSHOTS=30`, `HIDDEN_MARKER`) |
| `crates/app/src/main.rs` | Entry: `app::run()`, flush stdio, exit code |
| `crates/app/src/app.rs` | Command dispatch and printed output |
| `crates/app/src/cli.rs` | Argument parsing + `HELP` + tests |
| `crates/app/src/win/*` | Win32 wrappers (see [architecture.md](architecture.md#4-win32-layer-win)) |
| `crates/app/src/engine/state.rs` | Data dir, markers, backups |
| `crates/app/src/engine/visibility/*` | autohide, hide, position, smart |
| `crates/style-dll/` | Stub cdylib for M5 |
| `tools/probe/` | M0 capability probe |
| `docs/` | This documentation set |
| `HANDOFF.md` | Session handoff notes for starting a new chat/milestone |

## 9. Working on the next milestone

1. Read [HANDOFF.md](../HANDOFF.md), [architecture.md](architecture.md), and the relevant milestone in [roadmap.md](roadmap.md).
2. Run `probe.exe` if the Windows build changed.
3. Implement in small steps; keep `cargo build --release` warning-free and `cargo test` green at each step.
4. Verify live on this machine (see section 6) and update [findings.md](findings.md) with any new OS observation.
5. Update [CHANGELOG.md](../CHANGELOG.md) and roadmap status; commit with specific file staging; ask before pushing.
