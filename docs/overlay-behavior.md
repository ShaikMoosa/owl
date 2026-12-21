# Overlay positioning and behavior (QAH-06)

`owl-core::overlay_behavior` is the pure `SMO-369` policy:

- `OverlayBehavior { anchor, margin, gap, max_stack, auto_close_ms }` with
  Left/Right/CursorDisplay anchor. `place(layout, size, cursor)` selects the
  monitor under cursor (or primary), clamps card size inside its physical work
  area and positions with margins. `stack(...)` returns non-overlapping slots
  within the work area, honoring `max_stack` and available height.
- `OverlayController::open` stacks newest card on top, deduplicates id, evicts
  oldest past max_stack and resets the injected-clock auto-close timer.
  `close` removes a card; empty stack clears timer.
- `temporarily_hide()` removes visibility but retains the same stack/session and
  pauses timer; `restore()` brings back exactly that state. Hover pauses the
  countdown; keyboard activity resets it. `advance(ms)` returns ids closed by
  timeout; `update_behavior` applies live preferences, including disabling or
  enabling auto-close. Controller serializes for persistence.

Tests cover negative-origin multi-monitor placement, oversized clamping,
cursor-half anchoring, stacked bounds, rapid captures, hover/timeout, hide/
restore, keyboard reset, live preference update and snapshot roundtrip.

Native overlay windows, multi-display movement animation and tray hide
indication are UI/platform follow-up; this engine does not create windows or IO.
