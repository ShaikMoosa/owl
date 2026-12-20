# Capture geometry and self-timer design

## Intent

Lay the coordinate and timing foundation required by every Owl capture mode
(`SMO-353` CAP-01 and `SMO-358` CAP-06) without pretending that screen-pixel
capture itself is complete.

## Goals

- Physical-pixel rectangles with exact, edge-consistent conversion to logical
  coordinates at 100–200% per-monitor DPI.
- Monitor metadata: stable device-derived id, bounds, work area, primary flag,
  refresh rate when available.
- Windows enumeration of visible top-level windows in z-order with title,
  owner, bounds, process, visibility/minimized state and icon handle.
- A deterministic self-timer state machine with fake-clock tests for fire once,
  pause, resume, cancel and invalid delays; defaults come from saved settings.
- Tauri commands expose monitor/window snapshots to the renderer for later
  overlay/editor work.

## Non-goals

- No pixel capture, OCR, annotation or overlay window implementation in this
  slice. HWND/HICON handles are raw platform references for the next engine,
  not an authorization boundary.
- No fake DPI normalization at the UI layer. The geometry types are the single
  Rust source of truth.

## Approaches considered

1. **Keep Win32 structs in Tauri commands** — fast, but couples capture modes to
   Tauri and leaves no deterministic geometry tests. Rejected.
2. **Adopt a third-party capture crate as the model** — gives a screenshot API,
   but hides coordinate/DPI edge cases and brings heavier runtime dependencies
   before the capture engine is designed. Rejected for this slice.
3. **Pure geometry + separate Windows adapter (selected)** — `owl-core` owns
   serializable types and edge rounding; a small platform crate calls tested
   Win32 APIs; Tauri only forwards snapshots. Trade-off: a new workspace crate
   and cfg(windows) code to maintain.

## Design

### Geometry (`owl-core::geometry`)

- `RectI { x, y, width, height }` uses signed physical pixels. Empty rectangles
  are valid for clipping but not for capture selection.
- `Dpi { x, y }` stores positive dots-per-inch (96 = 100%). Conversion uses
  integer round-half-away-from-zero on each edge, not float rounding of
  origin+size, so adjacent rectangles remain contiguous at mixed DPI.
- `MonitorGeometry { id, device_name, bounds, work_area, dpi, refresh_hz,
  primary }`; `id` is derived from the stable Win32 display device name.
- `MonitorLayout { monitors }` supplies virtual bounds, nearest/containing
  monitor lookup, primary lookup and clamping of a restored rectangle into the
  current work area (off-screen recovery).
- Logical rectangles are local to a monitor; physical rectangles use the
  virtual desktop. `MonitorGeometry::logical_to_physical` and its inverse are
  explicit about that boundary.

### Windows adapter (`owl-platform-windows`)

- `list_monitors` uses `EnumDisplayMonitors`, `GetMonitorInfoW`,
  `GetDpiForMonitor(MDT_EFFECTIVE_DPI)` and `EnumDisplaySettingsW` for the
  current refresh rate.
- `list_windows` enumerates top-level windows with `EnumWindows` (top-to-bottom
  z-order), filters invisible/minimized/own-process/cloaked windows, records
  owner, title, pid and class, prefers DWM extended frame bounds then
  `GetWindowRect`, and records the class/window icon handle when present.
- Errors return a typed `PlatformError`; an empty monitor list is an error,
  never fabricated geometry.

### Tauri boundary

`list_monitors` and `list_windows` commands return the serializable snapshots.
The renderer remains untrusted; no raw HWND operation is exposed.

### Self-timer (`owl-core::timer`)

- `SelfTimer::start(delay_seconds: i64)` rejects zero/negative/overlong values.
- State is `Running`, `Paused`, `Cancelled` or `Fired`.
- `advance(Duration)` is the injected monotonic clock; it decrements only while
  running. Crossing zero fires exactly once. Paused time does not count.
- `pause`, `resume`, `cancel`, `take_fired` are pure transitions. Tests use
  explicit `Duration` values, not wall-clock sleeps.
- `SelfTimer::from_settings(&Settings)` uses the validated saved
  `screenshots.self_timer_seconds`.

## Safety and privacy

Window titles are user data but stay in memory/local snapshot; no logging or
upload. The adapter never captures pixels. Raw HWND/HICON values are serialized
only for local renderer IPC and are not accepted back as privileged commands.

## Acceptance mapping

- Negative-origin multi-monitor and mixed 100/150/200% round-trip tests.
- Stable ids across repeated `MonitorLayout` snapshots and primary lookup.
- Windows adapter compile/local smoke; unit tests for filtering policy via
  pure `WindowSnapshot::is_capturable` over fixtures.
- Timer tests for delay bounds, exactly-once fire, pause/resume, cancel,
  saved-setting default and no sleep-based flakiness.
