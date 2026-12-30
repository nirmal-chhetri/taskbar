# CLI Reference

`taskbar-manager.exe` is both the CLI and the daemon binary. A single executable, no separate console build.

```text
taskbar-manager <command> [args]
```

## Invocation notes

- The binary is built as a GUI-subsystem executable (`#![windows_subsystem = "windows"]`).
  - When launched with arguments from an interactive console, it calls `AttachConsole(ATTACH_PARENT_PROCESS)` so output appears in the existing console window.
  - When stdout is redirected (pipes, files, script capture — e.g. `taskbar-manager status | cat` in Git Bash), output is captured normally.
  - Running with no arguments prints help (attach may fail silently; piping is the reliable way to capture output in terminals that create a new console).
- Output goes to stdout; errors are printed as `error: <message>` lines on stdout and return a non-zero exit code.
- The CLI never requires administrator rights. It only touches `HKCU` and `%APPDATA%\TaskbarManager`.

## Exit codes

| Code | Meaning |
| --- | --- |
| `0` | Success (also `help`, and read-only commands) |
| `1` | Command failed at runtime (e.g. auto-hide did not stick, no taskbar window, daemon did not stop) |
| `2` | Usage error (unknown command or argument); error line plus full help are printed |

## Commands

| Command | Summary |
| --- | --- |
| [`status`](#status) | Show taskbar state (read-only) |
| [`hide`](#hide) | Hide the taskbar until `show` or recovery |
| [`show`](#show) | Show the taskbar and clear the hidden marker |
| [`autohide [on\|off]`](#autohide-onoff) | Get or set native auto-hide |
| [`smart [on\|off\|status]`](#smart-onoffstatus) | Smart auto-hide daemon (default: status) |
| [`position [left\|top\|right\|bottom]`](#position-lefttoprightbottom) | Get or set taskbar edge |
| `help`, `--help`, `-h` | Show help |

Unknown commands print `error: unknown command: <x>`, the help text, and exit `2`.

### `status`

Read-only snapshot of everything the visibility engine knows.

```text
taskbars: 1
  hwnd=0x101c8 class=Shell_TrayWnd visible=yes rect=(0, 816, 1536, 864)
autohide: off
position: registry=bottom live=bottom
hidden_marker: no
smart: off
```

Fields:

| Field | Meaning |
| --- | --- |
| `taskbars: N` | Number of taskbar windows found (`Shell_TrayWnd` + `Shell_SecondaryTrayWnd` top-levels) |
| `hwnd=0x... class=... visible=yes\|no rect=(l, t, r, b)` | One line per taskbar window: handle, class, visibility, current window rect |
| `autohide: on\|off` | Native auto-hide via `ABM_GETSTATE & ABS_AUTOHIDE` |
| `position: registry=<edge> live=<edge>` | Edge from `StuckRects3\Settings` vs live `ABM_GETTASKBARPOS` (each `left`/`top`/`right`/`bottom`/`unknown`) |
| `hidden_marker: no` or `yes (run \`show\` to restore)` | Whether `hidden.flag` exists |
| `smart: off` | No daemon window found |
| `smart: running (no response)` | Daemon window exists but `TBM_MSG_QUERY` timed out (500 ms) |
| `smart: running` + flags | Daemon answered; one line each: `enabled`, `forced_autohide`, `maximized`, `overlap`, `suppressed`, `hold` (`yes`/`no`) |

### `hide`

Hides every taskbar window (`ShowWindow(SW_HIDE)`) and writes the `hidden.flag` marker.

```text
taskbar hidden (1 window(s)); run `show` to restore
```

- Error (exit 1): `no taskbar window found`.
- The taskbar is only hidden in memory of explorer; the marker exists so a crashed or forgotten hide can be detected and undone (`status` shows `hidden_marker: yes`, `smart on` recovers automatically, `show` restores).
- Note: explorer may recreate the taskbar (e.g. after an explorer restart), in which case the hidden state is lost; the marker stays until `show` or recovery runs.

### `show`

Shows every taskbar window (`ShowWindow(SW_SHOW)`) and deletes `hidden.flag`.

```text
taskbar shown (1 window(s)); marker cleared
```

- Works even if the taskbar was not hidden by this tool (e.g. after an explorer restart). Error (exit 1): `no taskbar window found`.

### `autohide [on|off]`

| Form | Behaviour |
| --- | --- |
| `autohide` | Print `autohide: on` or `autohide: off` |
| `autohide on` | Enable native auto-hide via `ABM_SETSTATE` (`ABS_AUTOHIDE`), verify by read-back |
| `autohide off` | Disable native auto-hide via `ABM_SETSTATE` (`ABS_ALWAYSONTOP`), verify by read-back |

```text
> taskbar-manager autohide on
autohide: on
```

- If the taskbar is already in the requested state, the call is a no-op that still prints the current state.
- Error (exit 1): `auto-hide change to on did not stick (reads off)` (or the reverse) when the read-back disagrees.
- Invalid argument: `error: unknown autohide argument: <x>` (exit 2).

### `smart [on|off|status]`

Smart auto-hide daemon. `smart` with no argument is the same as `smart status`.

#### `smart on`

Runs in the foreground until stopped. Startup sequence:

1. If a daemon is already running: `error: smart auto-hide is already running` (exit 1).
2. Crash recovery: if `hidden.flag` exists → taskbar restored, `recovered: taskbar was hidden by a previous run; restored`. If `smart.flag` exists → auto-hide restored to the recorded pre-smart state, `recovered: restored auto-hide to <on|off> from a previous run`.
3. Records current auto-hide state in `smart.flag` (`1` = on, `0` = off).
4. Creates the hidden daemon window, installs WinEvent hooks (warning `warning: one or more WinEvent hooks failed to install; smart mode will be less responsive` if either fails), applies EcoQoS + low memory priority + working-set trim, performs an initial evaluation.
5. Prints:

```text
smart auto-hide: running (original auto-hide: off); run `smart off` to stop
```

Then blocks in the message loop. Stop it with `smart off`, Ctrl+C in the owning console, or `WM_ENDSESSION`/`WM_CLOSE` to the daemon window. On clean stop, if smart mode had forced auto-hide on, auto-hide is restored to the recorded original state and `smart.flag` is deleted.

While running, the daemon:

- Enables native auto-hide when the foreground window is maximized or overlaps a taskbar resting rect (not for ignored shell classes like desktop/taskbar),
- Disables it again when that no longer holds,
- Does nothing while the foreground is Start / Task View / shell transition (`hold`),
- Suppresses everything when a fullscreen app/presentation is active (`QUNS` busy / D3D fullscreen / presentation mode, or the foreground window covers its monitor),
- Stops interfering if the user turns auto-hide off externally until the next non-want evaluation (`external_guard`),
- Never disables auto-hide that the user enabled themselves (it only undoes its own force),
- Reacts to `TaskbarCreated` (explorer restart) by refreshing taskbar rects and re-evaluating.

#### `smart off`

```text
smart auto-hide: stopped
```

or `smart auto-hide: not running` if no daemon was found. Sends `WM_CLOSE` to the daemon window and polls for its disappearance (up to 2 s). Error (exit 1): `smart auto-hide did not stop in time`.

#### `smart status`

```text
smart: running
  enabled: yes
  forced_autohide: yes
  maximized: yes
  overlap: yes
  suppressed: no
  hold: no
```

| Line | Meaning |
| --- | --- |
| `enabled` | Smart mode active (always `yes` while the daemon runs) |
| `forced_autohide` | Auto-hide is on **because smart mode turned it on** |
| `maximized` | Last evaluation: foreground window is maximized |
| `overlap` | Last evaluation: foreground window intersects a resting taskbar rect |
| `suppressed` | Last evaluation: fullscreen/presentation suppression active |
| `hold` | Last evaluation: transient shell UI (Start, Task View) holds the state |

When no daemon is running: `smart: off`. If the daemon window exists but does not answer within 500 ms: `smart: running (no response)`.

Internal bitmask (`TBM_MSG_QUERY` return value): `1` running, `2` enabled, `4` forced, `8` maximized, `16` overlap, `32` suppressed, `64` hold.

### `position [left|top|right|bottom]`

| Form | Behaviour |
| --- | --- |
| `position` | Read-only: `position: <registry edge> (live: <live edge>)` |
| `position <edge>` | Attempt to move the taskbar to `<edge>` |

Read-only output:

```text
position: bottom (live: bottom)
```

Set protocol (all safety steps always run):

1. Read `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StuckRects3\Settings`; if registry edge and live edge already equal the target → `position already <edge>` (exit 0).
2. Save the original blob to `%APPDATA%\TaskbarManager\stuckrects3.bak`.
3. Write the edge dword at offset 12, broadcast `WM_SETTINGCHANGE` `"ShellState"`, poll live edge for up to 800 ms.
4. On success: `position set to <edge>` (exit 0).
5. On failure: restore original bytes, notify again, exit 1:

```text
error: explorer did not move the taskbar live; registry restored to bottom
```

Other errors (exit 1): `cannot open StuckRects3 for writing`, `StuckRects3\Settings is missing`, `StuckRects3\Settings has unexpected size <n>`, `registry write to StuckRects3\Settings failed`, and backup write errors.

> **Known limitation (Windows 11 26H2 build 26300):** explorer does not apply the edge change live from registry + `WM_SETTINGCHANGE`, so `position <edge>` currently always rolls back with the error above. The read path works. See [findings.md](findings.md).

Invalid edge: `error: unknown position: <x> (use left, top, right, bottom)` (exit 2).

### `help`

Prints the built-in help text (same for `--help`, `-h`, no arguments) and exits 0.

```text
taskbar-manager — lightweight Windows 11 taskbar control

USAGE:
    taskbar-manager <command> [args]

COMMANDS:
    status                     Show taskbar state (read-only)
    hide                       Hide the taskbar until `show` or recovery
    show                       Show the taskbar and clear the hidden marker
    autohide [on|off]          Get or set native auto-hide
    smart [on|off|status]      Smart auto-hide daemon (default: status)
    position [left|top|right|bottom]
                               Get or set taskbar edge
    help, --help, -h           Show this help

NOTES:
    `smart on` runs in the foreground until `smart off`.
    Crash markers live in %APPDATA%\TaskbarManager.
```

## Files and state touched by the CLI

Directory: `%APPDATA%\TaskbarManager` (falls back to `%TEMP%\TaskbarManager` if `APPDATA` is unset).

| File | Created by | Removed by | Purpose |
| --- | --- | --- | --- |
| `hidden.flag` | `hide` | `show`, `smart on` recovery | Taskbar was hidden by this tool |
| `smart.flag` | `smart on` | `smart off`, session end, `smart on` recovery | Pre-smart auto-hide state (`1`/`0`) |
| `stuckrects3.bak` | `position <edge>` | overwritten on next attempt | Original `StuckRects3\Settings` blob |

Registry keys:

- `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StuckRects3` — read by `status`/`position`; written (with backup + rollback) only by `position <edge>`.
- `HKCU\Control Panel\NotifyIconSettings` — not used by the M1 CLI; planned for M2 tray commands.

## Planned CLI additions

Milestone details in [roadmap.md](roadmap.md). Planned command groups:

- `tray ...` (M2): show-all toggle, modes, rules, wildcard exclusions, reorder, snapshots/restore, status.
- `look ...` (M4): style, tint, opacity, dynamic states.
- `style ...` (M5): enable/disable/status of the XAML style DLL.
- `config ...` (M3): get/set `config.toml` values; `daemon`/`open`/`toggle` for the tray icon + panel process.

## Manual recovery

If the taskbar is hidden or behaving unexpectedly:

```sh
taskbar-manager show            # unhide
taskbar-manager autohide off    # turn off native auto-hide
taskbar-manager smart off       # stop smart daemon (restores original auto-hide)
```

If commands are unavailable, delete `%APPDATA%\TaskbarManager\hidden.flag` and `smart.flag`, and restart explorer (Task Manager → Windows Explorer → Restart). A fresh `smart on` also performs recovery automatically.
