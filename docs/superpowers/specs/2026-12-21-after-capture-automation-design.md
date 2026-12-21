# After-capture automation design

`SMO-370` QAH-07 pure engine. `CaptureTrigger::{Screenshot,Recording}` and
ordered `AfterCaptureAction::{ShowOverlay,CopyFile,Save,UploadAndLink,Annotate,Pin,OpenEditor}`.
`AutomationMatrix` maps each action to per-trigger enable booleans using the
same serializable schema for editor/runtime. `plan(trigger, overlay_available)`
emits enabled actions once in fixed order; if ShowOverlay is disabled or
unavailable it skips it and sets `alternate_confirmation: true`.
`execute(plan, executor)` invokes each action exactly once in order, records
completed/failed/cancelled outcomes, continues independent failures, and stops
at cancellation. `resume(plan, previous_report, executor)` skips prior
completed actions to avoid duplicate outputs while retrying pending work.
Failures preserve prior artifact results in the report; no filesystem/network IO
is performed by this pure orchestrator.
