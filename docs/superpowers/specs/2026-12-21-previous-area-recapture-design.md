# Previous-area recapture design

## Intent

Deliver `SMO-357` CAP-05's pure recapture policy: remember the last physical
selection per display, revalidate it against current monitors, and return a
clear fallback instead of capturing stale geometry.

## Design

- `PreviousAreaStore` owns `BTreeMap<monitor_id, PreviousArea>` plus one
  `last_monitor_id` selected most recently.
- `remember(monitor_id, selection: RectI, layout: &MonitorLayout)` validates the
  monitor exists, selection is non-empty and fully contained in its physical
  bounds. Stores exact physical `RectI`.
- `resolve(layout) -> PreviousAreaResolution`:
  - no remembered area → `None`
  - monitor id absent → `FallbackToArea { reason: DisplayDisconnected, message }`
  - selection no longer contained in monitor bounds → `FallbackToArea { reason: BoundsChanged, message }`
  - otherwise → `Recapture { monitor_id, physical_rect, logical_rect }`, where
    logical rect uses current geometry (exact physical recapture).
- DPI changes do not stale a physical selection if it remains in bounds; it is
  recaptured at exact physical pixels. `forget(monitor_id)` removes stale entry;
  `clear()` removes all. No captures/pixels are produced here.

## Tests

Remember/resolve exact selection, mixed-DPI unchanged physical region, monitor
disconnected fallback, display bounds shrink fallback, forget/clear, invalid
empty/out-of-bounds/unknown monitor rejected, most-recently-used display chosen.
