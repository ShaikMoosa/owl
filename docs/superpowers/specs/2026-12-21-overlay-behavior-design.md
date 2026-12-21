# Overlay behavior design

QAH-06 (`SMO-369`) pure controller: `OverlayBehavior` placement/stack against
`MonitorLayout` work areas; `OverlayController` stacks unique cards bounded by
max_stack, auto-close via injected `advance(ms)` with hover pause and keyboard
activity reset, temporary hide retaining session/stack, restore, live behavior
update and serde persistence. Native window/focus/tray indication are follow-up.
