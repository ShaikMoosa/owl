# Previous-area recapture policy

Implements the pure `SMO-357` CAP-05 memory/validation layer.

`PreviousAreaStore` remembers one exact virtual-desktop physical `RectI` per
display id (from `MonitorGeometry.id`) and the most recently used display.
`remember` rejects unknown monitors, empty selections and selections not fully
contained in the monitor bounds without mutating memory.

`resolve(&MonitorLayout)` returns:

- `None` when nothing is remembered;
- `FallbackToArea { DisplayDisconnected, message }` when the remembered display
  id is absent, telling the user to choose a new area;
- `FallbackToArea { BoundsChanged, message }` when resolution/layout changes
  made the physical rectangle stale;
- `Recapture { monitor_id, physical_rect, logical_rect }` when valid. The
  physical rectangle is unchanged (exact-pixel recapture); logical coordinates
  are recomputed using the monitor's current DPI.

`forget(monitor_id)` removes one stale entry and falls back to the most recent
remaining display; `clear()` removes all memory. Settings can disable/reassign
the shortcut using the same action registry as other capture commands.

Actual pixel capture/history persistence and overlay reuse are wired by later
controller tickets; this module has no OS I/O and tests mixed-DPI replay,
disconnect, bounds shrink, invalid input and multiple-display selection.
