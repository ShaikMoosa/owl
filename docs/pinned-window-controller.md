# Pinned-window controller (PIN-01/02)

`owl-core::pinned::PinnedManager` implements the pure `SMO-379`/`SMO-380`
controller: pin a non-empty image asset into a work-area-clamped rectangle
(stable ids), move/resize with optional aspect lock, opacity 10–100%, monitor
tracking, serializable state, restore after restart only for existing source
assets (clamped when displays change), unpin without deleting source assets.

Lock mode sets click-through and exposes `lock_indicator_visible()` for a
high-contrast recovery affordance; explicit `unlock` (keyboard/tray path) clears
both, and click-through cannot be disabled while lock mode is active.

Tests cover clamping/mixed-monitor movement, aspect resize, opacity bounds,
serde restart, missing-source cleanup and geometry re-clamp, lock/click-through
guards and unpin semantics. Native always-on-top OS windows, drag hit-testing
and visual chrome remain platform/UI follow-up; this module performs no OS I/O.
