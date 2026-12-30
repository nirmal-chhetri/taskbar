# UI Design

Visual and interaction design for the Taskbar Manager panel (planned M3, rendered with pure Win32 + GDI). The reference mockup was approved as an Adwaita/libadwaita boxed-list preferences panel with light and dark themes and a three-way pill view switcher.

Reference mockup (generated during the design session, not yet an asset in the repo):
`taskbar-manager-v4-full` — full three-view Adwaita panel, light + dark.

## 1. Design direction

- **Libadwaita preferences**: rounded boxed lists on a soft background, hairline row separators, 12 px group titles, switches, linked segmented controls, pill buttons, expander rows.
- **Calm and monochrome-first**: accent color only on interactive/active controls, monochrome symbolic icons for rows, no gradients or shadows beyond a light card elevation.
- **Three top-level views**: **Visibility**, **Tray**, **Style**, selected by a centered 3-way pill switcher. Each view is a vertical stack of titled groups.
- **Light and dark**: both themes are first-class; `theme` follows system or is forced per panel (`light`/`dark` in `config.toml`). The mockup renders both side-by-side to verify parity.
- **Keyboard + pointer parity**: every control is reachable by Tab and operable by Space/Enter/arrows; hit targets ≥ 32 px tall.

## 2. Layout

```text
┌───────────────────────────────────────────────┐
│            ( Visibility | Tray | Style )      │  pill view switcher, centered
│                                               │
│  VISIBILITY                                   │  group title 12 px, fg2, weight 500
│  ┌─────────────────────────────────────────┐  │
│  │  Taskbar                    [switch]    │  │  card radius 12, row 56 px
│  │ ─────────────────────────────────────── │  │  hairline separator (inset)
│  │  Auto-hide                  [switch]    │  │
│  │ ─────────────────────────────────────── │  │
│  │  Smart auto-hide            [switch]    │  │
│  │    Maximized windows        [switch]    │  │  expander sub-rows (indented)
│  │    Overlapping windows      [switch]    │  │
│  │ ─────────────────────────────────────── │  │
│  │  Position      [ Left | Top | Right | Bottom ] │  linked segmented
│  └─────────────────────────────────────────┘  │
│                                               │
│  ... next group ...                           │
└───────────────────────────────────────────────┘
```

- Window: fixed-width popup panel (~420 px content width), height fits content, anchored near the tray icon / cursor. No title bar; draggable by header, Esc closes, click-outside closes, single instance.
- Padding: 24 px horizontal, 18 px vertical, 12 px between groups, 2 px between title and card.
- Cards: radius 12 px, fill `card`; first/last rows clip to the rounded corners; separators only between rows.

## 3. Design tokens

Colors (sRGB hex, from the approved mockup):

| Token | Light | Dark | Use |
| --- | --- | --- | --- |
| `bg` | `#fafafb` | `#1d1d20` | Window background |
| `card` | `#ffffff` | `#2b2b2e` | Group cards |
| `fg` | `#1e1e1e` | `#ffffff` | Primary text, active switch track off-state knob |
| `fg2` | `#5e5e62` | `#b0b0b4` | Secondary text, group titles |
| `fg3` | `#8a8a8f` | `#7f7f84` | Disabled text, hints |
| `line` | `rgba(0,0,0,0.10)` | `rgba(255,255,255,0.10)` | Hairlines, card borders |
| `accent` | `#3584e4` | `#78aeed` | Active switch track, selected segment/pill, links |
| `accent.fg` | `#ffffff` | `#1d1d20` | Text/knob on accent |
| `brand` | `#3584e4` | `#3584e4` | Brand / track color |
| `hover` | `rgba(0,0,0,0.05)` | `rgba(255,255,255,0.07)` | Row and button hover |
| `active` | `rgba(0,0,0,0.10)` | `rgba(255,255,255,0.12)` | Pressed |
| `switch.off` | `rgba(0,0,0,0.16)` | `rgba(255,255,255,0.20)` | Switch track when off |

Typography: system UI font (`Segoe UI Variable` / `Segoe UI`), sizes in logical px at 96 DPI:

| Role | Size | Weight | Color |
| --- | --- | --- | --- |
| Group title | 12 | 500 | `fg2` |
| Row title | 14 | 400 (500 selected/active) | `fg` |
| Row subtitle / value | 12 | 400 | `fg2` |
| Button label | 13 | 500 | `fg` / `accent.fg` on accent |
| Segment label | 13 | 400 (500 selected) | `fg` / `accent.fg` selected |

Metrics: card radius 12; row padding 14 px horizontal; switch 46 × 26 with 20 px knob (2 px inset, 3 px travel margin); segment height 30, pill radius 8; button height 30, pill radius 15; focus ring 2 px `accent` offset 2 px; icon 16 × 16, stroke 1.5 px symbolic.

## 4. Components

| Component | Spec | States |
| --- | --- | --- |
| **Boxed list** | Card with rows; optional expander sub-rows | — |
| **Row** | Title (left) + control (right); optional subtitle; clickable rows toggle/take focus | normal, hover, focus, disabled |
| **Switch** | 46 × 26 track pill, 20 px knob left (off) / right (on), animated 120 ms ease | off, on, hover, focus, disabled; indeterminate not used |
| **Linked segmented** | Rounded container, N equal segments joined by hairlines, selected segment filled `accent` | selected, hover, focus |
| **Pill button** | 30 px pill button; default transparent with border `line`; suggested = filled `accent`; destructive = red text | normal, hover, active, disabled |
| **Expander row** | Row with rotating chevron (right → down), indented sub-rows when open; chevron rotates 150 ms | collapsed, expanded, hover, focus |
| **Rule list** | Card of app rows: icon + executable name + subtitles (status) + switch/action button; `All` / `Restore` buttons in group header or footer; used for tray rules and wildcard exclusions | per-row switch or add/remove |
| **Style cycler** | Row whose right control is a cycling button or select showing the current style name | click cycles Clear → Blur → Acrylic → Opaque → Normal |
| **Range (opacity)** | Track 4 px pill, filled portion `accent`, knob 20 px; value label at the right; paired with a tint color swatch button | drag, arrow keys, focus |
| **Swatch** | 24 × 24 rounded color preview button opening a small palette popover | normal, focus |
| **View switcher** | Centered pill segmented with three segments (Visibility, Tray, Style); selected segment filled `accent` with `accent.fg` text | selected, hover, focus |

## 5. Views

### 5.1 Visibility (implemented capabilities from M1, exposed in UI in M3)

- Group **Visibility**:
  - `Taskbar` — master switch (hides/shows; equivalent to `hide` / `show`, with crash marker and automatic restore).
  - `Auto-hide` — native auto-hide switch (`autohide on/off`).
  - `Smart auto-hide` — switch (`smart on/off`) plus an expander revealing rules:
    - `Maximized windows` (always on; shown as informational switch with subtitle "Auto-hide when a window is maximized").
    - `Overlapping windows` (always on; subtitle "Auto-hide when a window covers the taskbar").
    - Subtitle when enabled shows what the daemon is doing: "Active — auto-hide on" / "Waiting" (from `smart status` bits: `forced_autohide`, `maximized`, `overlap`, `suppressed`, `hold`).
  - `Position` — linked segmented `Left | Top | Right | Bottom`; reflects live edge. On builds where live move is unsupported, choosing a different segment shows an inline error row "Explorer did not move the taskbar; restored to Bottom" instead of silently failing.

### 5.2 Tray (M2 engine, M3 UI)

- Group **Tray**:
  - `Show all icons` — switch (Windows "Show hidden icons" / tray overflow behaviour; mode Full vs Custom).
  - `Mode` — linked segmented `Full | Custom | Compact`:
    - Full: show all tray icons in the tray (hide overflow).
    - Custom: per-app rules decide visibility (default hidden unless promoted).
    - Compact: only explicitly promoted icons shown; rest stay in overflow.
  - `Apps` rule list: rows of app icon + name + executable path, switch on the right to promote/hide, `All` and `Restore` actions, overflow menu to remove a rule. Sorted by current tray order (`UIOrderList`).
  - `Exclusions` — wildcard patterns (e.g. `*updater*`, `node*`) with add/remove rows; excluded apps are never auto-hidden/promoted.
  - `Order` — drag-to-reorder list mirroring `UIOrderList`; changes persist with backup + verification; visible only in modes where order matters.
  - `Snapshots` — list of the last snapshots (up to 30) with `Restore` per row; `Restore` is a pill button; `Create snapshot` action.
  - Footer status line: guard state ("Watching for changes", "Re-applied after change", "Explorer restarted — reapplied").

### 5.3 Style (M4/M5)

- Group **Look**:
  - `Style` — style cycler: Clear → Blur → Acrylic → Opaque → Normal, with subtitle explaining the current style.
  - `Tint` — color swatch + hex; opens palette popover.
  - `Opacity` — range slider (0–100%) with value label; disabled for Opaque/Normal where it has no effect.
  - `Dynamic states` — expander listing the six states with checkboxes/switches: Maximized window, Start open, Search open, Task View open, Battery saver, Fullscreen app. Each state toggles whether the style applies in that state (e.g. force opaque for maximized).
- Group **XAML styling (advanced)**:
  - `Enable XAML styling` — switch, off by default; warning subtitle "Loads tbm_style_dll into Explorer. Kill switch: press Ctrl+Alt+Shift+F12 / run `style off`." Confirmation dialog before first enable.
  - `Presets` — radio list of presets; `Build` info line; `Status`: Loaded / Busy (another XAML diagnostics consumer) / Disabled.

## 6. Tray icon and context menu (M3)

- Tray icon: monochrome taskbar glyph, left-click opens panel (toggles), right-click opens a small native context menu mirroring the panel's top-level actions: Open, Taskbar (checkable), Auto-hide (checkable), Smart auto-hide (checkable), Look submenu (styles), Quit.
- Menu items use the same toggles as the panel; state is shared in-process with the daemon.
- Quit: stops smart mode (restores original auto-hide), clears look styling, removes tray icon. Hidden-taskbar marker and `smart.flag` remain the only persisted crash-safety state.

## 7. GDI rendering plan (M3)

- **One layout pass is the single source of truth** for paint, hit-testing, and keyboard focus traversal (`ui/layout.rs` emits a flat list of `Node { rect, kind, id, state }`; `paint.rs`, `input.rs`, and focus navigation consume the same list).
- **Double buffering**: paint into a cached memory DIB sized to the window (`CreateCompatibleBitmap` + `CreateCompatibleDC`); `BitBlt` on `WM_PAINT`. The back buffer is freed on `WM_CLOSE` (panel hidden) so idle memory stays low; window itself is created once, hidden, and shown on demand (warm open ≤ 10 ms target, cold ≤ 25 ms).
- **Painting**: `FillRect`/`RoundRect` with GDI+ free anti-aliased rounded corners via `CreateRoundRectRgn` + `FillRgn` or polygon paths; text via `DrawTextW` with `ClearType` quality; primitive-only icons (symbolic, drawn with GDI paths/lines) embedded in `assets` as compact glyph code rather than bitmaps where possible; app icons from `ExtractIconEx`/`SHGetFileInfo` cached by path, freed when the panel closes.
- **Text scaling / DPI**: process is per-monitor DPI aware (`SetProcessDpiAwarenessContext`); layout uses a `scale` factor from `GetDpiForWindow`; all metrics in logical px × scale.
- **Theme**: `theme.rs` holds the two token sets above; dark mode follows `AppsUseLightTheme` registry value (`HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize`) unless forced in config.
- **Animation budget**: only switch knob travel, chevron rotation, and expander height, 120–150 ms, driven by a single timer during animation only; disabled under "show animations" system setting; zero timers when idle.
- **No GDI object leaks**: ≤ 40 GDI objects enforced; fonts/pens/brushes cached for panel lifetime and released on destroy.
- **Keyboard**: Tab/Shift+Tab move focus along layout order; Space toggles switches; Enter activates buttons; Left/Right adjusts segments, range, and cycler; Esc closes panel; access keys not required.
- **Accessibility**: role and state exposed via MSAA/UIA `WM_GETOBJECT` (`UI_Accessibility` feature: `LresultFromObject` + simple `IAccessible`/`IRawElementProviderSimple` implementation for rows, switches, buttons) with the row title as Name and switch state as ToggleState; minimum contrast 4.5:1 for text (tokens above are chosen for it), 3:1 for controls.
- **Mockup parity checks** (M3): side-by-side screenshot comparison with the v4 mockup for light and dark, all three views.

## 8. Microcopy guidelines

- Sentence case everywhere ("Smart auto-hide", not "Smart Auto-Hide").
- Subtitles explain behaviour in one line, never implementation ("Auto-hide when a window is maximized").
- Errors appear inline in the group where the action happened, in plain language, with the restored state ("Explorer did not move the taskbar; restored to Bottom").
- All user-visible strings go through `i18n.rs` keys (M3) so ~30 locales (M6) can be added without touching layout.
