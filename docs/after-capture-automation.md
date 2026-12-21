# After-capture automation matrix

`owl-core::after_capture` implements the pure `SMO-370` QAH-07 engine.

- `AutomationMatrix` maps the seven ordered actions (`ShowOverlay`, `CopyFile`,
  `Save`, `UploadAndLink`, `Annotate`, `Pin`, `OpenEditor`) to independent
  screenshot/recording flags. The same serde schema is intended for Settings
  editor and runtime.
- `plan(trigger, overlay_available)` returns enabled actions once in canonical
  order. If overlay is disabled or unavailable it is omitted and
  `alternate_confirmation` is set so UX must provide another confirmation.
- `execute_plan` calls the executor once per action in order; a failed action
  is recorded but later independent actions continue. A `Cancelled` result
  stops further executors and marks remaining actions cancelled.
- `resume_plan` keeps earlier `Completed` outputs (so they are not duplicated),
  retries failed/pending actions and reports new results.
- File/network/UI IO is injected by the caller; this module performs none.

Tests cover trigger ordering, JSON roundtrip, overlay fallback, independent
failure continuation, cancellation and idempotent resume.
