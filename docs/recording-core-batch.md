# Recording core batch

## `owl-core::recording_preflight` — REC-01 (`SMO-392`)

`RecordingMode` explains Standard/GIF/Studio requirements. `evaluate(mode,
capabilities, last_used)` returns a typed report for screen permission,
displays/windows, disk budget, H.264 encoder, microphone permission/devices,
system audio, camera and Studio signal support. Missing required capability is
an Error with actionable remediation; optional devices are explicitly Optional
with remediation. Last-used source falls back to first available. Refresh is
the caller's rescan; actual device enumeration lives in platform tickets.

## `owl-core::recording_state` — REC-02 (`SMO-393`)

Injected-clock state machine: Idle→Preflight→Countdown→Recording⇄Paused→
Finalizing→Ready/Editing, plus recoverable Error and cancel. Pause suppresses
elapsed-time advancement; countdown does not count as recorded time; stop only
from recording/paused and finalize exactly once; Studio finalize enters Editing,
Standard enters Ready; invalid transitions do not mutate; audit log records
transitions. Actual HUD UI/recorder indicator/capture hookup remain follow-up.
