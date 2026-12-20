# Capture geometry and self-timer

This slice covers Hoopoe `SMO-353` (CAP-01) and `SMO-358` (CAP-06), and advances
the off-screen recovery helper of `SMO-349` (PLT-05).

## Coordinate rules

`owl-core::geometry` is the only coordinate model:

- `RectI { x, y, width, height }` stores signed, half-open physical pixels.
  `right()`/`bottom()` and `is_empty()` derive edges; intersection/union never
  fabricate negative-sized rectangles.
- `PointI` is a physical virtual-desktop point (negative coordinates are valid
  for monitors left of or above the primary).
- `Dpi { x, y }` stores dots-per-inch (96 = 100%). `scale_x()`/`scale_y()` are
  convenience floats; all conversion uses integer edge rounding.
- Logical rectangles in `MonitorGeometry` are **local DIPs** (origin 0,0 of the
  monitor). Physical rectangles are virtual-desktop pixels.
- `MonitorGeometry::logical_to_physical` and `physical_to_logical` round each
  edge separately with round-half-away-from-zero (`round_div`). They do not
  compute `origin + rounded(size)`, which can introduce one-pixel seams.
- `MonitorLayout::virtual_bounds`, `primary`, `monitor_at`,
  `clamp_to_work_area` support capture and window placement. Clamping keeps a
  partly visible window on its current display, sends fully offscreen windows
  to the primary work area, and caps oversized windows without going negative.

Tests in `geometry.rs` cover a negative-origin 150% + 200% layout, edge
rounding at 125%, monitor lookup/virtual bounds, off-screen recovery and
rectangle algebra.

## Windows snapshots — `owl-platform-windows`

`list_monitors()` uses `EnumDisplayMonitors`/`GetMonitorInfoW`, obtains
effective DPI via `GetDpiForMonitor`, and queries current refresh rate through
`EnumDisplaySettingsW`. Each `MonitorGeometry` contains:

| Field | Meaning |
|---|---|
| `id` | `win:<device name>` derived from the display device, stable across refresh/enumeration order |
| `device_name` | Win32 display device (e.g. `\\.\DISPLAY1`) |
| `bounds` / `work_area` | physical monitor and work rectangles |
| `dpi` | per-axis effective DPI (fallback 96 on query failure) |
| `refresh_hz` | current mode frequency when reported |
| `primary` | Win32 primary flag |

`list_windows()` enumerates top-level windows in top-to-bottom z-order and
returns only capturable windows. Snapshots contain `hwnd`, `title`,
`class_name`, `owner_hwnd`, DWM-aware `bounds` (fallback `GetWindowRect`),
z-order, visibility/minimized flags, process id and class/icon handle when
available. Invisible, minimized, own-process, DWM-cloaked tool/filtered windows
and empty rectangles are excluded. Handles are opaque local identifiers; no
Tauri command accepts handles as privileged input.

Tauri commands `list_monitors` and `list_windows` return these serializable
snapshots. Both are async commands using `spawn_blocking`, so Win32 enumeration
and cross-process metadata queries never run on the Tauri main thread. Cheap
visibility/minimized/cloak/tool/bounds filters run before title, class or icon
queries. Non-Windows builds return a typed unsupported error. The platform
layer never captures pixels.

## Self-timer semantics

`owl-core::timer::SelfTimer` has `Running`, `Paused`, `Cancelled`, `Fired`
states. `start(delay_seconds)` accepts integers `1..=3600`; zero, negative and
overlong values return `TimerError::InvalidDelay`. `from_settings(&Settings)`
uses the saved validated `screenshots.self_timer_seconds`.

`advance(Duration)` is the only clock input. While running it subtracts exact
`Duration` time (no sub-millisecond truncation, including 60Hz tick cadences),
clamps overshoot to zero, and returns `true` exactly once on the
transition to `Fired`. Paused/cancelled/fired timers ignore further advances;
`pause`, `resume`, `cancel` are pure boolean transitions. Tests use explicit
`Duration` values (no sleeps/wall-clock flakes) for exact fire, overshoot,
pause/resume, cancellation and saved-setting defaults.

## Remaining work

- Pixel capture, area/overlay window recipes, selection overlays and capture
  controllers consume these APIs in later CAP/PLT tickets.
- DisplayHotplug/full mixed-DPI smoke on physical 150–200% monitors is still a
  manual beta task; the current Windows adapter is covered by local enumeration
  smoke tests and CI compile.
